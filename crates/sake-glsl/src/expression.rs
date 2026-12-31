//! 式と、代入の左辺。名前は HLSL での書き方に変える。

use crate::prelude;
use crate::relational;
pub(crate) use crate::spelling::{spelled, unspelled};
use crate::Refused;
use crate::builtins;
use crate::fixed;
use crate::kind::{Kind, Operator};
use crate::parse::Parser;
use crate::records::Member;
use crate::tokens::Token;
use crate::tree::{Expr, Node, Stage, Storage, Place};

/// 式の入れ子の深さの上限。これより深いソースは断る。
pub(crate) const DEPTH: u8 = 64;

/// 名前の指す値。
pub(crate) struct Named {
    pub(crate) text: String,
    pub(crate) kind: Kind,
    pub(crate) writable: bool,
    /// 配列なら要素の数。
    pub(crate) length: Option<u16>,
}

/// 一つの組の成分の字から、`xyzw` の書き方を作る。`limit` より後の成分は指せない。
pub(crate) fn swizzle(text: &[u8], limit: u8) -> Option<String> {
    if text.is_empty() || text.len() > 4 || limit > 4 {
        return None;
    }
    [b"xyzw", b"rgba", b"stpq"].iter().find_map(|set| {
        text.iter()
            .map(|letter| set.iter().zip(b"xyzw").take(usize::from(limit)).find(|(one, _)| *one == letter).map(|(_, &to)| char::from(to)))
            .collect()
    })
}

/// 整数の書かれた数。`0` で始まれば 8 進、`0x` で始まれば 16 進。`08` は前処理が二つの数に分けて、読めない。
fn integer(text: Vec<u8>) -> Result<Expr, Refused> {
    let hex = text.strip_prefix(b"0x").or_else(|| text.strip_prefix(b"0X"));
    let read = match hex {
        Some(digits) => !digits.is_empty() && digits.iter().all(u8::is_ascii_hexdigit),
        None => text.iter().all(u8::is_ascii_digit),
    };
    if !read {
        return Err(Refused::Syntax);
    }
    Ok(Expr { node: Node::Literal(text), kind: Kind::Int })
}

impl Parser {
    /// 名前の指す値。
    pub(crate) fn named(&mut self, name: &[u8]) -> Result<Named, Refused> {
        let vertex = self.shader.stage == Stage::Vertex;
        let found = |text: &str, kind, writable| Ok(Named { text: text.to_owned(), kind, writable, length: None });
        match name {
            b"gl_Position" if vertex => return found("o.gl_Position", Kind::Vec4, true),
            // 他の段の出力は無い。
            b"gl_Position" => return Err(Refused::Invalid),
            b"gl_FragColor" | b"gl_FragData" | b"gl_FragCoord" | b"gl_FrontFacing" => return self.drawn(name),
            b"gl_Vertex" if vertex => {
                self.shader.positioned = true;
                return found("i.gl_Vertex", Kind::Vec4, false);
            }
            b"gl_FrontColor" if vertex => {
                self.shader.fronted = true;
                return found("o.gl_FrontColor", Kind::Vec4, true);
            }
            b"gl_Color" if !vertex => {
                self.shader.fronted = true;
                return found("i.gl_FrontColor", Kind::Vec4, false);
            }
            b"gl_TexCoord" => {
                let text = if vertex { "o.gl_TexCoord" } else { "i.gl_TexCoord" };
                return Ok(Named { text: text.to_owned(), kind: Kind::Vec4, writable: vertex, length: Some(u16::from(self.shader.coords)) });
            }
            b"gl_Normal" if vertex => {
                self.shader.normal = true;
                return found("i.gl_Normal", Kind::Vec3, false);
            }
            b"gl_Color" if vertex => {
                self.shader.colored = true;
                return found("i.gl_Color", Kind::Vec4, false);
            }
            _ => {}
        }
        if let Some((&(matrix, kind), used)) = crate::MATRICES.iter().zip(&mut self.shader.matrices).find(|((matrix, _), _)| matrix.as_bytes() == name) {
            *used = true;
            return found(matrix, kind, false);
        }
        if let Some((unit, held)) = fixed::UNITS.iter().zip(&mut self.shader.multi).find(|(unit, _)| vertex && unit.as_bytes() == name) {
            *held = true;
            return found(&format!("i.{unit}"), Kind::Vec4, false);
        }
        if let Some(local) = self.locals.iter().rev().find(|local| local.variable.name == name) {
            return Ok(Named { text: local.text.clone(), kind: local.variable.kind, writable: !local.constant, length: local.variable.length });
        }
        let global = self.shader.globals.iter().find(|global| global.variable.name == name).ok_or(Refused::Name)?;
        let kind = global.variable.kind;
        let attribute = global.storage == Storage::Attribute;
        let (text, writable) = match global.storage {
            Storage::Uniform => (spelled("u_", name), false),
            Storage::Attribute => (spelled("i.a_", name), false),
            Storage::Varying if vertex => (spelled("o.v_", name), true),
            Storage::Varying => (spelled("i.v_", name), false),
            Storage::Private => (spelled("g_", name), true),
            Storage::Constant => (spelled("g_", name), false),
        };
        let length = global.variable.length;
        if attribute && !self.shader.reads.iter().any(|read| read == name) {
            self.shader.reads.push(name.to_vec());
        }
        Ok(Named { text, kind, writable, length })
    }

    /// 代入の左辺。`word` はもう取った名前。
    pub(crate) fn target(&mut self, word: &[u8]) -> Result<(Place, Kind), Refused> {
        // `gl_FragCoord` には、どの段でも書けない。
        if word == b"gl_FragCoord" {
            return Err(Refused::Invalid);
        }
        if self.instance(word).is_some_and(|shape| shape.uniform) {
            return Err(Refused::Invalid);
        }
        let Member::Leaf(word, chosen) = self.member(word)? else { return Err(Refused::Syntax) };
        let named = self.named(&word)?;
        if !named.writable {
            return Err(Refused::Invalid);
        }
        let element = match (chosen, named.length) {
            (Some(index), _) => Some(index),
            (None, Some(length)) => Some(self.placed(length)?),
            (None, None) => None,
        };
        let mut place = Place { element, ..Place::whole(named.text, named.kind) };
        if !self.eat(b".") {
            return Ok((place, named.kind));
        }
        let picked = swizzle(&self.word()?, named.kind.components()).ok_or(Refused::Invalid)?;
        let twice = picked.chars().enumerate().any(|(at, one)| picked.chars().skip(at.saturating_add(1)).any(|other| other == one));
        let kind = Kind::sized(named.kind, picked.len()).filter(|_| !twice && named.kind.is_vector()).ok_or(Refused::Invalid)?;
        place.picked = picked;
        Ok((place, kind))
    }

    /// 名前 `name` の利用者の宣言が無いか。
    fn calls_unhidden(&self, name: &[u8]) -> bool {
        let hidden = self.locals.iter().any(|local| local.variable.name == name) || self.shader.globals.iter().any(|global| global.variable.name == name);
        !hidden && !self.shader.functions.iter().any(|function| function.name == name)
    }

    /// 利用者の変数の隠していない組み込み関数の呼び出しか。
    fn calls_builtin(&self, name: &[u8]) -> bool {
        self.calls_unhidden(name) && (builtins::is_builtin(name, self.version) || relational::is_relational(name))
    }

    /// 呼び出しの `(` からの引数。
    pub(crate) fn arguments(&mut self, depth: u8) -> Result<Vec<Expr>, Refused> {
        self.expect(b"(")?;
        let mut parts = Vec::new();
        while !self.eat(b")") {
            if !parts.is_empty() {
                self.expect(b",")?;
            }
            parts.push(self.ternary(depth)?);
        }
        Ok(parts)
    }

    /// 組み込み関数の呼び出し。名前の後から。
    fn invocation(&mut self, name: &[u8], depth: u8) -> Result<Expr, Refused> {
        let parts = self.arguments(depth)?;
        if builtins::is_slope(name) {
            if self.shader.stage != Stage::Fragment {
                return Err(Refused::Invalid);
            }
            self.shader.sloped = true;
        }
        if relational::is_relational(name) { relational::call(name, parts) } else { builtins::call(name, parts, self.version) }
    }

    /// 型でも `ftransform` でもない名前の値。利用者の関数か、組み込み関数か、変数。
    fn referred(&mut self, word: &[u8], depth: u8) -> Result<Expr, Refused> {
        if self.instance(word).is_some() {
            // 構造体の全体は、代入と初めの値の他では読まない。
            let Member::Leaf(path, chosen) = self.member(word)? else { return Err(Refused::Syntax) };
            let named = self.named(&path)?;
            return match chosen {
                Some(index) => Ok(Expr { node: Node::Element(named.text, index), kind: named.kind }),
                None => self.valued(named, depth),
            };
        }
        if self.constructs_record(word) {
            return Err(Refused::Syntax);
        }
        if self.calls_function(word) {
            let invocation = self.invocation_of(word, depth)?;
            // 構造体の答えは、全体の値を置く所の他では読まない。
            if invocation.record.is_some() {
                return Err(Refused::Syntax);
            }
            let kind = invocation.gives.ok_or(Refused::Invalid)?;
            return Ok(Expr { node: Node::Invoke(invocation.called, invocation.arguments, invocation.written), kind });
        }
        if (word == b"texture2D" || word == b"texture2DProj") && self.calls_unhidden(word) {
            return self.sampled(depth, word == b"texture2DProj");
        }
        if self.calls_builtin(word) {
            return self.invocation(word, depth);
        }
        let call = matches!(self.peek(), Some(Token::Mark(mark)) if mark == b"(");
        match self.named(word) {
            Ok(named) => self.valued(named, depth),
            Err(Refused::Name) if self.declares_later(word) => Err(Refused::Invalid),
            // 組み込みの変数は `gl_` で始まり、関数と型は言語の名前だけなので、他の宣言の無い名前は必ず誤り。
            Err(Refused::Name) if call && !self.exists_unread(word) => Err(Refused::Invalid),
            Err(Refused::Name) if !call && !word.starts_with(b"gl_") => Err(Refused::Invalid),
            Err(refused) => Err(refused),
        }
    }

    /// 変数の値か、配列の要素。`sampler2D` の値は、`texture2D` の引数の他では読まない。
    fn valued(&mut self, named: Named, depth: u8) -> Result<Expr, Refused> {
        if named.kind == Kind::Sampler2D {
            return Err(Refused::Syntax);
        }
        match named.length {
            Some(length) => self.indexed(named.text, named.kind, length, depth),
            None => Ok(Expr { node: Node::Name(named.text), kind: named.kind }),
        }
    }

    /// 名前、数、組み立て、括弧、単項の演算。
    fn primary(&mut self, depth: u8) -> Result<Expr, Refused> {
        let depth = depth.checked_sub(1).ok_or(Refused::Syntax)?;
        match self.take()? {
            Token::Integer(text) => integer(text),
            Token::Float(text) => Ok(Expr { node: Node::Literal(text), kind: Kind::Float }),
            Token::Word(word) if word == b"true" || word == b"false" => Ok(Expr { node: Node::Literal(word), kind: Kind::Bool }),
            Token::Word(word) => match Kind::named(&word) {
                Some(kind) => self.build(kind, depth),
                None if word == b"ftransform" => self.transform(),
                None => self.referred(&word, depth),
            },
            Token::Mark(mark) if mark == b"(" => {
                let inner = self.ternary(depth)?;
                self.expect(b")")?;
                Ok(inner)
            }
            Token::Mark(mark) if mark == b"-" || mark == b"+" => {
                let inner = self.postfix(depth)?;
                if inner.kind.base() == Kind::Bool {
                    Err(Refused::Invalid)
                } else if mark == b"+" {
                    Ok(inner)
                } else {
                    Ok(Expr { kind: inner.kind, node: Node::Negate(Box::new(inner)) })
                }
            }
            Token::Mark(mark) if mark == b"!" => {
                let inner = self.postfix(depth)?;
                if inner.kind == Kind::Bool { Ok(Expr { kind: Kind::Bool, node: Node::Not(Box::new(inner)) }) } else { Err(Refused::Invalid) }
            }
            // `%` とビットの演算は 1.30 から。
            Token::Mark(mark) if mark == b"~" => Err(Refused::Invalid),
            Token::Mark(_) => Err(Refused::Syntax),
        }
    }

    /// `ftransform()` は、固定の機能の行列を `gl_Vertex` に掛けたもの。
    fn transform(&mut self) -> Result<Expr, Refused> {
        self.expect(b"(")?;
        self.expect(b")")?;
        if self.shader.stage != Stage::Vertex {
            return Err(Refused::Name);
        }
        let [_, product, ..] = &mut self.shader.matrices;
        *product = true;
        let [_, (name, _), ..] = crate::MATRICES;
        let matrix = Expr { node: Node::Name(name.to_owned()), kind: Kind::Mat4 };
        self.shader.positioned = true;
        let vertex = Expr { node: Node::Name("i.gl_Vertex".to_owned()), kind: Kind::Vec4 };
        Ok(Expr { node: Node::Binary(Operator::Multiply, Box::new(matrix), Box::new(vertex)), kind: Kind::Vec4 })
    }

    /// 後ろに成分の取り出しを書ける式。
    pub(crate) fn postfix(&mut self, depth: u8) -> Result<Expr, Refused> {
        let mut value = self.primary(depth)?;
        loop {
            if value.kind.order().is_some() && self.eat(b"[") {
                value = self.column(value, depth)?;
                continue;
            }
            if !self.eat(b".") {
                break;
            }
            let vector = value.kind.is_vector();
            let picked = swizzle(&self.word()?, value.kind.components()).filter(|_| vector).ok_or(Refused::Invalid)?;
            let kind = Kind::sized(value.kind, picked.len()).ok_or(Refused::Invalid)?;
            value = Expr { node: Node::Pick(Box::new(value), picked), kind };
        }
        Ok(value)
    }

    /// 行列 `value` の、`[` の後の番号の列。
    fn column(&mut self, value: Expr, depth: u8) -> Result<Expr, Refused> {
        let index = self.ternary(depth)?;
        self.expect(b"]")?;
        let order = value.kind.order().ok_or(Refused::Invalid)?;
        // 書いた数の番号だけを読む。範囲の外は配列と同じくコンパイルに失敗する (guest/gl2deriv.golden)。
        let (Node::Literal(text), Kind::Int) = (&index.node, index.kind) else { return Err(Refused::Syntax) };
        let at = core::str::from_utf8(text).ok().and_then(|text| text.parse::<u8>().ok()).filter(|at| *at < order).ok_or(Refused::Invalid)?;
        let kind = Kind::sized(Kind::Float, order.into()).ok_or(Refused::Invalid)?;
        Ok(Expr { node: Node::Call(prelude::column(order, at), vec![value]), kind })
    }
}
