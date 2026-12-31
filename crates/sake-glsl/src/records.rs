//! 構造体。値は持たず、欄ごとの変数に分ける。変数 `s` の欄 `color` は、名前が `s.color` の変数で、
//! 一様変数の名前もこの形になる (guest/gl2struct)。全体の代入と組み立ては、欄ごとの代入にする。

mod call;
mod declare;

use crate::Refused;
use crate::kind::Kind;
use crate::parse::{Parser, RESERVED};
use crate::tokens::Token;
use crate::tree::{Expr, Node};

/// 欄と引数の型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spec {
    Plain(Kind),
    Record(usize),
}

/// 欄。
#[derive(Clone)]
struct Field {
    name: Vec<u8>,
    spec: Spec,
    length: Option<u16>,
}

/// 構造体の型。名前の無い型は、空の名前を持つ。
pub(crate) struct Record {
    name: Vec<u8>,
    fields: Vec<Field>,
}

/// 名前の指すもの。構造体の配列の要素なら、番号を持つ。
pub(crate) enum Member {
    /// 構造体でない変数か欄の名前。
    Leaf(Vec<u8>, Option<Box<Expr>>),
    /// 構造体の全体。
    Whole(Vec<u8>, usize, Option<Box<Expr>>),
}

/// 構造体の変数の型と形。
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub(crate) id: usize,
    /// 配列なら要素の数。欄の変数は、要素の数の配列になる。
    pub(crate) length: Option<u16>,
    /// 一様変数の配列の写し。書けない。
    pub(crate) uniform: bool,
}

/// 一つの欄の変数。
pub(crate) struct Cell {
    pub(crate) name: Vec<u8>,
    pub(crate) kind: Kind,
    pub(crate) length: Option<u16>,
}

/// `path` の欄 `field`。
fn joined(path: &[u8], field: &[u8]) -> Vec<u8> {
    [path, b".", field].concat()
}

impl Parser {
    /// 宣言した構造体の型の名前。
    pub(crate) fn record_named(&self, name: &[u8]) -> Option<usize> {
        self.records.iter().position(|record| !record.name.is_empty() && record.name == name)
    }

    /// 構造体の変数の名前なら、その形。内側の別の変数が隠していれば違う。
    pub(crate) fn instance(&self, name: &[u8]) -> Option<Shape> {
        match self.locals.iter().rev().find(|local| local.variable.name == name) {
            Some(local) => local.record.map(|id| Shape { id, length: local.variable.length, uniform: false }),
            None => self.instances.iter().find(|(held, _)| held == name).map(|&(_, shape)| shape),
        }
    }

    /// 型の欄の変数の並び。
    pub(crate) fn cells(&self, id: usize, path: &[u8], out: &mut Vec<Cell>) -> Result<(), Refused> {
        for field in &self.records.get(id).ok_or(Refused::Syntax)?.fields {
            let name = joined(path, &field.name);
            match field.spec {
                Spec::Plain(kind) => out.push(Cell { name, kind, length: field.length }),
                Spec::Record(inner) => self.cells(inner, &name, out)?,
            }
        }
        Ok(())
    }

    /// `word` に続く `[番号]` と `.欄` を、構造体でない欄まで取る。
    pub(crate) fn member(&mut self, word: &[u8]) -> Result<Member, Refused> {
        let Some(shape) = self.instance(word) else { return Ok(Member::Leaf(word.to_vec(), None)) };
        let mut id = shape.id;
        // 配列の全体と `.length()` は読まない。
        let element = match shape.length {
            Some(length) if matches!(self.peek(), Some(Token::Mark(mark)) if mark == b"[") => Some(self.placed(length)?),
            Some(_) => return Err(Refused::Syntax),
            None => None,
        };
        let mut path = word.to_vec();
        while self.eat(b".") {
            let wanted = self.word()?;
            let field = self.records.get(id).and_then(|record| record.fields.iter().find(|field| field.name == wanted)).ok_or(Refused::Invalid)?;
            path = joined(&path, &wanted);
            match field.spec {
                Spec::Plain(_) => return Ok(Member::Leaf(path, element)),
                Spec::Record(inner) => id = inner,
            }
        }
        Ok(Member::Whole(path, id, element))
    }

    /// `struct` の後の、名前と `{ 欄 }`。
    pub(super) fn defined(&mut self) -> Result<usize, Refused> {
        let name = if self.eat(b"{") {
            Vec::new()
        } else {
            let name = self.word()?;
            if RESERVED.contains(&name.as_slice()) || Kind::named(&name, self.version).is_some() || name.starts_with(b"gl_") || self.record_named(&name).is_some() {
                return Err(Refused::Invalid);
            }
            if self.shader.globals.iter().any(|global| global.variable.name == name) || self.shader.functions.iter().any(|function| function.name == name) {
                return Err(Refused::Invalid);
            }
            self.expect(b"{")?;
            name
        };
        let mut fields: Vec<Field> = Vec::new();
        while !self.eat(b"}") {
            let word = self.word()?;
            let spec = match (Kind::named(&word, self.version), self.record_named(&word)) {
                (Some(kind), _) => Spec::Plain(kind),
                (None, Some(id)) => Spec::Record(id),
                (None, None) => return Err(self.no_type(&word)),
            };
            loop {
                let field = self.word()?;
                let length = self.sized()?;
                if fields.iter().any(|held| held.name == field) || RESERVED.contains(&field.as_slice()) {
                    return Err(Refused::Invalid);
                }
                // 構造体の配列は読まない。
                if length.is_some() && matches!(spec, Spec::Record(_)) {
                    return Err(Refused::Syntax);
                }
                fields.push(Field { name: field, spec, length });
                if !self.eat(b",") {
                    break;
                }
            }
            self.expect(b";")?;
        }
        if fields.is_empty() {
            return Err(Refused::Invalid);
        }
        self.records.push(Record { name, fields });
        Ok(self.records.len().saturating_sub(1))
    }

    /// 型の所の語が構造体なら、その型。`struct` はここで定義する。
    pub(super) fn typed(&mut self, word: &[u8]) -> Result<usize, Refused> {
        if word == b"struct" { self.defined() } else { self.record_named(word).ok_or(Refused::Syntax) }
    }

    /// 構造体の全体の値を、欄の順の式にする。型の組み立てか、同じ型の構造体の名前。
    pub(crate) fn record_value(&mut self, id: usize) -> Result<Vec<Expr>, Refused> {
        let word = self.word()?;
        if self.instance(&word).is_none() && self.record_named(&word) == Some(id) {
            return self.record_built(id);
        }
        let Member::Whole(path, held, element) = self.member(&word)? else { return Err(Refused::Syntax) };
        if held != id {
            return Err(Refused::Invalid);
        }
        let mut cells = Vec::new();
        self.cells(id, &path, &mut cells)?;
        cells.into_iter().map(|cell| {
            // 配列の欄の写しは読まない。
            if cell.length.is_some() {
                return Err(Refused::Syntax);
            }
            let text = self.named(&cell.name)?.text;
            let node = match &element {
                Some(index) => Node::Element(text, index.clone()),
                None => Node::Name(text),
            };
            Ok(Expr { node, kind: cell.kind })
        }).collect()
    }

    /// 型の組み立ての `(` からの引数。欄と同じ順と型で並べる。
    fn record_built(&mut self, id: usize) -> Result<Vec<Expr>, Refused> {
        let fields = self.records.get(id).ok_or(Refused::Syntax)?.fields.clone();
        self.expect(b"(")?;
        let mut values = Vec::new();
        for (at, field) in fields.iter().enumerate() {
            if at > 0 && !self.eat(b",") {
                return Err(Refused::Invalid);
            }
            // 配列の値は読まない。
            if field.length.is_some() {
                return Err(Refused::Syntax);
            }
            match field.spec {
                Spec::Record(inner) => values.extend(self.record_value(inner)?),
                Spec::Plain(kind) => {
                    let value = self.expression()?;
                    self.fits(value.kind, kind)?;
                    values.push(value);
                }
            }
        }
        if self.eat(b")") { Ok(values) } else { Err(Refused::Invalid) }
    }

    /// 式の初めの語が構造体の型なら、値は読まない。
    pub(crate) fn constructs_record(&self, word: &[u8]) -> bool {
        self.record_named(word).is_some() && self.instance(word).is_none() && matches!(self.peek(), Some(Token::Mark(mark)) if mark == b"(")
    }
}

#[cfg(test)]
mod tests {
    use crate::expression::{spelled, unspelled};
    use crate::{Refused, Stage, read};

    #[test]
    fn member_names_come_back_from_their_spelling() {
        for name in ["plain", "a_u", "a[1].b_c", "one.b_c", "one_b.c", "a._d.u_", "one.two.three"] {
            let text = spelled("", name.as_bytes());
            assert!(!text.contains('.'), "{text}");
            assert_eq!(unspelled(&text), name.as_bytes(), "{text}");
        }
        assert_ne!(spelled("", b"one.b_c"), spelled("", b"one_b.c"));
    }

    #[test]
    fn unsupported_or_wrong_uses_of_structures_are_refused() {
        for (body, refused) in [
            ("S a; S b; bool c = a == b;", Refused::Syntax),
            ("S a[2]; S b[2] = a;", Refused::Invalid),
            ("S a[2]; a = a;", Refused::Syntax),
            ("S a[2]; float c = a[2].x;", Refused::Invalid),
            ("held[0].x = 1.0;", Refused::Invalid),
            ("held[1] = S(1.0);", Refused::Invalid),
            ("S a; float c = a.y;", Refused::Invalid),
            ("S a = S(1.0, 2.0);", Refused::Invalid),
            ("T t; S a = t;", Refused::Invalid),
            ("const S a = S(1.0); a.x = 2.0;", Refused::Invalid),
            ("float c = made().x;", Refused::Syntax),
            ("take(made());", Refused::Syntax),
            ("T t; take(t);", Refused::Invalid),
            ("set(S(1.0));", Refused::Invalid),
            ("T t = made();", Refused::Invalid),
        ] {
            let source = format!("struct S {{ float x; }};\nstruct T {{ float y; }};\nS made() {{ return S(1.0); }}\nvoid take(S s) {{}}\nvoid set(out S s) {{ s = S(2.0); }}\nuniform S held[2];\nvoid main() {{ {body} gl_Position = vec4(0.0); }}");
            assert_eq!(read(Stage::Vertex, source.as_bytes()).err(), Some(refused), "{body}");
        }
        for source in ["struct S { float x; };\nvarying S s;\nvoid main() {}", "struct S { float x; };\nattribute S s;\nvoid main() {}"] {
            assert_eq!(read(Stage::Vertex, source.as_bytes()).err(), Some(Refused::Invalid), "{source}");
        }
    }
}
