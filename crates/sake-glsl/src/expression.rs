//! 式と、代入の左辺。名前は HLSL での書き方に変える。

use crate::Refused;
use crate::builtins;
use crate::kind::{Kind, Operator, Sides};
use crate::parse::Parser;
use crate::prelude;
use crate::tokens::{Token, Version};
use crate::tree::{Expr, Node, Stage, Storage};

/// 式の入れ子の深さの上限。これより深いソースは断る。
pub(crate) const DEPTH: u8 = 64;

/// 名前の指す値。
struct Named {
    text: String,
    kind: Kind,
    writable: bool,
}

/// 利用者の名前の、HLSL での書き方。
pub(crate) fn spelled(prefix: &str, name: &[u8]) -> String {
    format!("{prefix}{}", String::from_utf8_lossy(name))
}

/// 一つの組の成分の字から、`xyzw` の書き方を作る。`limit` より後の成分は指せない。
fn swizzle(text: &[u8], limit: u8) -> Option<String> {
    if text.is_empty() || text.len() > 4 || limit > 4 {
        return None;
    }
    [b"xyzw", b"rgba", b"stpq"].iter().find_map(|set| {
        text.iter()
            .map(|letter| set.iter().zip(b"xyzw").take(usize::from(limit)).find(|(one, _)| *one == letter).map(|(_, &to)| char::from(to)))
            .collect()
    })
}

impl Parser {
    /// 名前の指す値。
    fn named(&mut self, name: &[u8]) -> Result<Named, Refused> {
        let vertex = self.shader.stage == Stage::Vertex;
        let found = |text: &str, kind, writable| Ok(Named { text: text.to_owned(), kind, writable });
        match name {
            b"gl_Position" if vertex => return found("o.gl_Position", Kind::Vec4, true),
            b"gl_FragColor" if !vertex => return found("o_color", Kind::Vec4, true),
            b"gl_Vertex" if vertex => return found("i.gl_Vertex", Kind::Vec4, false),
            b"gl_Color" if vertex => {
                self.shader.colored = true;
                return found("i.gl_Color", Kind::Vec4, false);
            }
            b"gl_ModelViewProjectionMatrix" => {
                self.shader.transformed = true;
                return found("gl_ModelViewProjectionMatrix", Kind::Mat4, false);
            }
            _ => {}
        }
        if let Some(local) = self.locals.iter().find(|local| local.name == name) {
            return Ok(Named { text: spelled("l_", name), kind: local.kind, writable: true });
        }
        let global = self.shader.globals.iter().find(|global| global.variable.name == name).ok_or(Refused::Name)?;
        let kind = global.variable.kind;
        let (text, writable) = match global.storage {
            Storage::Uniform => (spelled("u_", name), false),
            Storage::Attribute => (spelled("i.a_", name), false),
            Storage::Varying if vertex => (spelled("o.v_", name), true),
            Storage::Varying => (spelled("i.v_", name), false),
        };
        Ok(Named { text, kind, writable })
    }

    /// 代入の左辺。`word` はもう取った名前。
    pub(crate) fn target(&mut self, word: &[u8]) -> Result<(String, Kind), Refused> {
        let named = self.named(word)?;
        if !named.writable {
            return Err(Refused::Invalid);
        }
        if !self.eat(b".") {
            return Ok((named.text, named.kind));
        }
        let picked = swizzle(&self.word()?, named.kind.components()).ok_or(Refused::Invalid)?;
        let twice = picked.chars().enumerate().any(|(at, one)| picked.chars().skip(at.saturating_add(1)).any(|other| other == one));
        let kind = Kind::of_components(picked.len()).filter(|_| !twice && named.kind.is_vector()).ok_or(Refused::Invalid)?;
        Ok((format!("{}.{picked}", named.text), kind))
    }

    /// 型の組み立て。`(` の前まで読んである。
    fn build(&mut self, kind: Kind, depth: u8) -> Result<Expr, Refused> {
        self.expect(b"(")?;
        let mut parts = Vec::new();
        loop {
            parts.push(self.sum(depth)?);
            if !self.eat(b",") {
                break;
            }
        }
        self.expect(b")")?;
        if let Some(order) = kind.order() {
            return self.matrix(kind, order, parts);
        }
        let total = parts.iter().fold(0_usize, |sum, part| sum.saturating_add(usize::from(part.kind.components())));
        let plain = parts.iter().all(|part| part.kind.order().is_none());
        // 一つの小数はベクトルの全ての成分になる。他は、成分の数がちょうど合うものだけを読む。
        let spread = parts.len() == 1 && total == 1;
        if plain && (spread || total == usize::from(kind.components())) {
            Ok(Expr { node: Node::Build(parts), kind })
        } else if plain && !spread && total < usize::from(kind.components()) {
            Err(Refused::Invalid)
        } else {
            Err(Refused::Type)
        }
    }

    /// 行列の組み立て。一つの数は対角、行列は大きさを変えた写し (1.20 から)、他は列の順に成分を並べる。
    fn matrix(&self, kind: Kind, order: u8, parts: Vec<Expr>) -> Result<Expr, Refused> {
        let lone = parts.len() == 1;
        if let Some(from) = parts.iter().find_map(|part| part.kind.order()) {
            // 行列の引数は、他の引数と並べられない。
            return match parts.into_iter().next() {
                Some(part) if lone && self.version == Version::V120 => Ok(Expr { node: Node::Call(prelude::resized(from, order), vec![part]), kind }),
                _ => Err(Refused::Invalid),
            };
        }
        let total = parts.iter().fold(0_usize, |sum, part| sum.saturating_add(usize::from(part.kind.components())));
        match parts.as_slice() {
            [one] if total == 1 => Ok(Expr { node: Node::Call(prelude::diagonal(order), vec![one.clone()]), kind }),
            _ if total == usize::from(kind.components()) => Ok(Expr { node: Node::Columns(parts), kind }),
            _ if total < usize::from(kind.components()) => Err(Refused::Invalid),
            _ => Err(Refused::Type),
        }
    }

    /// 利用者の変数の隠していない組み込み関数の呼び出しか。
    fn calls_builtin(&self, name: &[u8]) -> bool {
        let hidden = self.locals.iter().any(|local| local.name == name) || self.shader.globals.iter().any(|global| global.variable.name == name);
        !hidden && builtins::is_builtin(name)
    }

    /// 呼び出しの `(` からの引数。
    pub(crate) fn arguments(&mut self, depth: u8) -> Result<Vec<Expr>, Refused> {
        self.expect(b"(")?;
        let mut parts = Vec::new();
        while !self.eat(b")") {
            if !parts.is_empty() {
                self.expect(b",")?;
            }
            parts.push(self.sum(depth)?);
        }
        Ok(parts)
    }

    /// 組み込み関数の呼び出し。名前の後から。
    fn invocation(&mut self, name: &[u8], depth: u8) -> Result<Expr, Refused> {
        let parts = self.arguments(depth)?;
        builtins::call(name, parts, self.version)
    }

    /// 型でも `ftransform` でもない名前の値。利用者の関数か、組み込み関数か、変数。
    fn referred(&mut self, word: &[u8], depth: u8) -> Result<Expr, Refused> {
        if self.calls_function(word) {
            let invocation = self.invocation_of(word, depth)?;
            let kind = invocation.gives.ok_or(Refused::Invalid)?;
            return Ok(Expr { node: Node::Call(invocation.called, invocation.arguments), kind });
        }
        if self.calls_builtin(word) {
            return self.invocation(word, depth);
        }
        match self.named(word) {
            Ok(named) => Ok(Expr { node: Node::Name(named.text), kind: named.kind }),
            Err(Refused::Name) if self.declares_later(word) => Err(Refused::Invalid),
            Err(refused) => Err(refused),
        }
    }

    /// 名前、数、組み立て、括弧。
    fn primary(&mut self, depth: u8) -> Result<Expr, Refused> {
        let depth = depth.checked_sub(1).ok_or(Refused::Syntax)?;
        match self.take()? {
            Token::Integer(text) if text.iter().all(u8::is_ascii_digit) => Ok(Expr { node: Node::Literal(text), kind: Kind::Int }),
            Token::Float(text) => Ok(Expr { node: Node::Literal(text), kind: Kind::Float }),
            Token::Word(word) => match Kind::named(&word) {
                Some(kind) => self.build(kind, depth),
                None if word == b"ftransform" => self.transform(),
                None => self.referred(&word, depth),
            },
            Token::Mark(mark) if mark == b"(" => {
                let inner = self.sum(depth)?;
                self.expect(b")")?;
                Ok(inner)
            }
            Token::Mark(mark) if mark == b"-" => {
                let inner = self.postfix(depth)?;
                Ok(Expr { kind: inner.kind, node: Node::Negate(Box::new(inner)) })
            }
            Token::Integer(_) | Token::Mark(_) => Err(Refused::Syntax),
        }
    }

    /// `ftransform()` は、固定の機能の行列を `gl_Vertex` に掛けたもの。
    fn transform(&mut self) -> Result<Expr, Refused> {
        self.expect(b"(")?;
        self.expect(b")")?;
        if self.shader.stage != Stage::Vertex {
            return Err(Refused::Name);
        }
        self.shader.transformed = true;
        let matrix = Expr { node: Node::Name("gl_ModelViewProjectionMatrix".to_owned()), kind: Kind::Mat4 };
        let vertex = Expr { node: Node::Name("i.gl_Vertex".to_owned()), kind: Kind::Vec4 };
        Ok(Expr { node: Node::Binary(Operator::Multiply, Box::new(matrix), Box::new(vertex)), kind: Kind::Vec4 })
    }

    /// 後ろに成分の取り出しを書ける式。
    fn postfix(&mut self, depth: u8) -> Result<Expr, Refused> {
        let mut value = self.primary(depth)?;
        while self.eat(b".") {
            let vector = value.kind.is_vector();
            let picked = swizzle(&self.word()?, value.kind.components()).filter(|_| vector).ok_or(Refused::Invalid)?;
            let kind = Kind::of_components(picked.len()).ok_or(Refused::Invalid)?;
            value = Expr { node: Node::Pick(Box::new(value), picked), kind };
        }
        Ok(value)
    }

    /// 同じ強さの演算の並び。
    fn chain(&mut self, depth: u8, operators: &[(&[u8], Operator)], next: fn(&mut Self, u8) -> Result<Expr, Refused>) -> Result<Expr, Refused> {
        let mut value = next(self, depth)?;
        let mut left = depth;
        while let Some(&(_, operator)) = operators.iter().find(|(mark, _)| self.eat(mark)) {
            left = left.checked_sub(1).ok_or(Refused::Syntax)?;
            let right = next(self, depth)?;
            let sides = Sides { left: value.kind, right: right.kind };
            let mixed = (value.kind == Kind::Int) != (right.kind == Kind::Int);
            if mixed && self.version == Version::V110 {
                return Err(Refused::Invalid);
            }
            let kind = operator.result(sides.promoted()).ok_or(Refused::Invalid)?;
            value = Expr { node: Node::Binary(operator, Box::new(value), Box::new(right)), kind };
        }
        Ok(value)
    }

    /// 掛けると割るの並び。
    fn product(&mut self, depth: u8) -> Result<Expr, Refused> {
        self.chain(depth, &[(b"*", Operator::Multiply), (b"/", Operator::Divide)], Self::postfix)
    }

    /// 足すと引くの並び。
    fn sum(&mut self, depth: u8) -> Result<Expr, Refused> {
        self.chain(depth, &[(b"+", Operator::Add), (b"-", Operator::Subtract)], Self::product)
    }

    /// 式。
    pub(crate) fn expression(&mut self) -> Result<Expr, Refused> {
        self.sum(DEPTH)
    }
}
