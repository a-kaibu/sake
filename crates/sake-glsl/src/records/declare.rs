//! 構造体の変数の宣言と、全体の代入。

use super::{Cell, Member};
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
            if self.sized()?.is_some() {
                return Err(Refused::Syntax);
            }
            let taken = self.instance(&name).is_some()
                || self.shader.globals.iter().any(|global| global.variable.name == name)
                || self.shader.functions.iter().any(|function| function.name == name);
            if taken {
                return Err(Refused::Invalid);
            }
            let mut cells = Vec::new();
            self.cells(id, &name, &mut cells)?;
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
            self.instances.push((name, id));
            if !self.eat(b",") {
                return self.expect(b";");
            }
        }
    }

    /// 関数の中の構造体の変数の宣言。型の名前の後から。
    pub(crate) fn record_local(&mut self, id: usize, constant: bool, out: &mut Vec<Statement>) -> Result<(), Refused> {
        loop {
            let name = self.declared(Kind::Float)?.name;
            if self.sized()?.is_some() {
                return Err(Refused::Syntax);
            }
            let mut cells = Vec::new();
            self.cells(id, &name, &mut cells)?;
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
            self.declare_record(name, id);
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
        let Member::Whole(path, id) = self.member(word)? else {
            self.at = start;
            out.push(self.assignment(word, None)?);
            return Ok(());
        };
        if !self.eat(b"=") {
            return Err(Refused::Syntax);
        }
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
            let kept = format!("kept{}", self.made);
            self.made = self.made.saturating_add(1);
            out.push(Statement::Declare(kept.clone(), cell.kind, Some(value)));
            let value = Expr { node: Node::Name(kept), kind: cell.kind };
            writes.push(Statement::Assign(Place::whole(named.text, cell.kind), value));
        }
        out.append(&mut writes);
        Ok(())
    }

    /// 構造体の変数の名前を見えるようにする。
    pub(crate) fn declare_record(&mut self, name: Vec<u8>, id: usize) {
        let text = spelled("record_", &name);
        self.locals.push(Local { variable: Variable { name, kind: Kind::Float, length: None }, text, constant: false, record: Some(id) });
    }
}
