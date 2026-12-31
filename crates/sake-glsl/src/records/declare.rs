//! 構造体の変数の宣言と、全体の代入。

use super::{Cell, Member, Shape};
use crate::Refused;
use crate::expression::spelled;
use crate::kind::Kind;
use crate::parse::{Local, Parser};
use crate::tree::{Expr, Global, Node, Place, Statement, Storage, Variable};

impl Parser {
    /// 大域の構造体の宣言。型の語の後から。
    pub(crate) fn record_global(&mut self, storage: Storage, word: &[u8]) -> Result<(), Refused> {
        self.locals.clear();
        self.scopes.clear();
        let id = self.typed(word)?;
        // 属性と段の間の値は、構造体にできない。
        if matches!(storage, Storage::Attribute | Storage::Varying) {
            return Err(Refused::Invalid);
        }
        if self.eat(b";") {
            return Ok(());
        }
        loop {
            let name = self.declared(Kind::Float)?.name;
            let length = self.sized()?;
            let taken = self.instance(&name).is_some()
                || self.shader.globals.iter().any(|global| global.variable.name == name)
                || self.shader.functions.iter().any(|function| function.name == name);
            if taken {
                return Err(Refused::Invalid);
            }
            let mut cells = Vec::new();
            self.cells(id, &name, &mut cells)?;
            if let Some(length) = length {
                self.record_array(storage, id, name, length, cells)?;
                if !self.eat(b",") {
                    return self.expect(b";");
                }
                continue;
            }
            let values = if self.eat(b"=") {
                if storage == Storage::Uniform {
                    return Err(Refused::Type);
                }
                let values = self.record_value(id)?;
                if !values.iter().all(|value| self.is_constant(value)) {
                    return Err(Refused::Invalid);
                }
                values.into_iter().map(Some).collect()
            } else if storage == Storage::Constant {
                return Err(Refused::Invalid);
            } else {
                vec![None; cells.len()]
            };
            for (Cell { name, kind, length }, value) in cells.into_iter().zip(values) {
                if kind == Kind::Sampler2D {
                    return Err(Refused::Syntax);
                }
                self.shader.globals.push(Global { storage, variable: Variable { name, kind, length }, value });
            }
            self.instances.push((name, Shape { id, length: None, uniform: false }));
            if !self.eat(b",") {
                return self.expect(b";");
            }
        }
    }

    /// 関数の中の構造体の変数の宣言。型の名前の後から。
    pub(crate) fn record_local(&mut self, id: usize, constant: bool, out: &mut Vec<Statement>) -> Result<(), Refused> {
        loop {
            let name = self.declared(Kind::Float)?.name;
            let size = self.sized()?;
            let mut cells = Vec::new();
            self.cells(id, &name, &mut cells)?;
            if let Some(size) = size {
                self.uninitialized(constant)?;
                self.declare_record(name, id, Some(size));
                for cell in cells {
                    // 配列の欄を持つ構造体の配列は読まない。
                    if cell.length.is_some() {
                        return Err(Refused::Syntax);
                    }
                    let text = self.declare(Variable { name: cell.name, kind: cell.kind, length: Some(size) }, constant);
                    out.push(Statement::Array(text, cell.kind, size));
                }
                if !self.eat(b",") {
                    return self.expect(b";");
                }
                continue;
            }
            // 初めの値の中では、新しい名前はまだ見えない。
            let values = if self.eat(b"=") {
                let values = self.record_given(id, out)?;
                if constant && !values.iter().all(|value| self.is_constant(value)) {
                    return Err(Refused::Invalid);
                }
                values.into_iter().map(Some).collect()
            } else if constant {
                return Err(Refused::Invalid);
            } else {
                vec![None; cells.len()]
            };
            self.declare_record(name, id, None);
            for (Cell { name, kind, length }, value) in cells.into_iter().zip(values) {
                let text = self.declare(Variable { name, kind, length }, constant);
                out.push(match length {
                    Some(length) => Statement::Array(text, kind, length),
                    None => Statement::Declare(text, kind, value),
                });
            }
            if !self.eat(b",") {
                return self.expect(b";");
            }
        }
    }

    /// 構造体の名前で始まる代入の文。`;` の前まで。
    pub(crate) fn record_statement(&mut self, word: &[u8], out: &mut Vec<Statement>) -> Result<(), Refused> {
        let start = self.at;
        let shape = self.instance(word);
        let Member::Whole(path, id, element) = self.member(word)? else {
            self.at = start;
            out.push(self.assignment(word, None)?);
            return Ok(());
        };
        if !self.eat(b"=") {
            return Err(Refused::Syntax);
        }
        if shape.is_some_and(|shape| shape.uniform) {
            return Err(Refused::Invalid);
        }
        // 番号は、欄を書き換える前に一度だけ取る。
        let element = element.map(|index| if matches!(index.node, Node::Literal(_)) { index } else { Box::new(self.kept(*index, out)) });
        let mut cells = Vec::new();
        self.cells(id, &path, &mut cells)?;
        let values = self.record_given(id, out)?;
        // 右辺が左辺の欄を読むので、全ての値を取ってから書く。
        let mut writes = Vec::new();
        for (cell, value) in cells.into_iter().zip(values) {
            let named = self.named(&cell.name)?;
            if !named.writable {
                return Err(Refused::Invalid);
            }
            let value = self.kept(value, out);
            writes.push(Statement::Assign(Place { element: element.clone(), ..Place::whole(named.text, cell.kind) }, value));
        }
        out.append(&mut writes);
        Ok(())
    }

    /// `value` を新しい変数に取る。
    fn kept(&mut self, value: Expr, out: &mut Vec<Statement>) -> Expr {
        let name = format!("kept{}", self.made);
        self.made = self.made.saturating_add(1);
        let kind = value.kind;
        out.push(Statement::Declare(name.clone(), kind, Some(value)));
        Expr { node: Node::Name(name), kind }
    }

    /// 大域の構造体の配列。一様変数は要素の欄ごとの一様変数を、欄ごとの配列に写して読む。
    fn record_array(&mut self, storage: Storage, id: usize, name: Vec<u8>, length: u16, cells: Vec<Cell>) -> Result<(), Refused> {
        // 配列の初めの値と `const` の配列は読まない。
        self.uninitialized(storage == Storage::Constant)?;
        let uniform = storage == Storage::Uniform;
        for Cell { name: field, kind, length: inner } in &cells {
            if inner.is_some() || *kind == Kind::Sampler2D {
                return Err(Refused::Syntax);
            }
            self.shader.globals.push(Global { storage: Storage::Private, variable: Variable { name: field.clone(), kind: *kind, length: Some(length) }, value: None });
        }
        // 一様変数の一覧は、要素ごとに欄が並ぶ (guest/gl2struct)。
        for at in (0..length).filter(|_| uniform) {
            for Cell { name: field, kind, .. } in &cells {
                let element = [name.as_slice(), format!("[{at}]").as_bytes(), field.get(name.len()..).ok_or(Refused::Syntax)?].concat();
                let index = Expr { node: Node::Literal(at.to_string().into_bytes()), kind: Kind::Int };
                let place = Place { element: Some(Box::new(index)), ..Place::whole(spelled("g_", field), *kind) };
                self.prologue.push(Statement::Assign(place, Expr { node: Node::Name(spelled("u_", &element)), kind: *kind }));
                self.shader.globals.push(Global { storage, variable: Variable { name: element, kind: *kind, length: None }, value: None });
            }
        }
        self.instances.push((name, Shape { id, length: Some(length), uniform }));
        Ok(())
    }

    /// 構造体の変数の名前を見えるようにする。
    pub(crate) fn declare_record(&mut self, name: Vec<u8>, id: usize, length: Option<u16>) {
        let text = spelled("record_", &name);
        self.locals.push(Local { variable: Variable { name, kind: Kind::Float, length }, text, constant: false, record: Some(id) });
    }
}
