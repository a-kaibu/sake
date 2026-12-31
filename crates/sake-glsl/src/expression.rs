//! 式と、代入の左辺。名前は HLSL での書き方に変える。

use crate::relational;
use crate::Refused;
use crate::builtins;
use crate::fixed;
use crate::kind::{Kind, Operator};
use crate::parse::Parser;
use crate::tokens::Token;
use crate::tree::{Expr, Node, Stage, Storage, Place};

/// 式の入れ子の深さの上限。これより深いソースは断る。
pub(crate) const DEPTH: u8 = 64;

/// 名前の指す値。
struct Named {
    text: String,
    kind: Kind,
    writable: bool,
    /// 配列なら要素の数。
    length: Option<u16>,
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

/// `gl_FragData` の要素の数 (`gl_MaxDrawBuffers`)。
const BUFFERS: u16 = 8;

impl Parser {
    /// 名前の指す値。
    fn named(&mut self, name: &[u8]) -> Result<Named, Refused> {
        let vertex = self.shader.stage == Stage::Vertex;
        let found = |text: &str, kind, writable| Ok(Named { text: text.to_owned(), kind, writable, length: None });
        match name {
            b"gl_Position" if vertex => return found("o.gl_Position", Kind::Vec4, true),
            // 他の段の出力は無い。
            b"gl_Position" => return Err(Refused::Invalid),
            b"gl_FragColor" if vertex => return Err(Refused::Invalid),
            b"gl_FragColor" if !vertex => {
                self.output(0)?;
                return found("o_color", Kind::Vec4, true);
            }
            b"gl_FragData" if !vertex => {
                self.output(1)?;
                return Ok(Named { text: "o_data".to_owned(), kind: Kind::Vec4, writable: true, length: Some(BUFFERS) });
            }
            // 画素の段だけの名前。
            b"gl_FragData" | b"gl_FragCoord" | b"gl_FrontFacing" if vertex => return Err(Refused::Invalid),
            b"gl_FragCoord" => {
                self.shader.located = true;
                // 奥行きと四つ目 (`z`、`w`) は実機の下の桁を出す規則が分かっていないので、読むシェーダーは断る。
                if !self.eat(b".") {
                    return Err(Refused::Name);
                }
                let picked = swizzle(&self.word()?, 2).ok_or(Refused::Name)?;
                let kind = Kind::sized(Kind::Vec4, picked.len()).ok_or(Refused::Name)?;
                return found(&format!("i.gl_FragCoord.{picked}"), kind, false);
            }
            b"gl_FrontFacing" => {
                self.shader.sided = true;
                return found("(i.gl_FrontFacing.x != 0.0)", Kind::Bool, false);
            }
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

    /// 画素の段の出力の名前 (0 は `gl_FragColor`、1 は `gl_FragData`) を使う。両方は使えない。
    fn output(&mut self, which: usize) -> Result<(), Refused> {
        for (at, used) in self.shader.outputs.iter_mut().enumerate() {
            if at == which {
                *used = true;
            } else if *used {
                return Err(Refused::Invalid);
            }
        }
        Ok(())
    }

    /// 代入の左辺。`word` はもう取った名前。
    pub(crate) fn target(&mut self, word: &[u8]) -> Result<(Place, Kind), Refused> {
        // `gl_FragCoord` には、どの段でも書けない。
        if word == b"gl_FragCoord" {
            return Err(Refused::Invalid);
        }
        let named = self.named(word)?;
        if !named.writable {
            return Err(Refused::Invalid);
        }
        let element = match named.length {
            Some(length) => Some(self.placed(length)?),
            None => None,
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
        self.calls_unhidden(name) && (builtins::is_builtin(name) || relational::is_relational(name))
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
        if relational::is_relational(name) { relational::call(name, parts) } else { builtins::call(name, parts, self.version) }
    }

    /// 型でも `ftransform` でもない名前の値。利用者の関数か、組み込み関数か、変数。
    fn referred(&mut self, word: &[u8], depth: u8) -> Result<Expr, Refused> {
        if self.calls_function(word) {
            let invocation = self.invocation_of(word, depth)?;
            let kind = invocation.gives.ok_or(Refused::Invalid)?;
            return Ok(Expr { node: Node::Invoke(invocation.called, invocation.arguments, invocation.written), kind });
        }
        if word == b"texture2D" && self.calls_unhidden(word) {
            return self.sampled(depth);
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
        self.shader.transformed = true;
        let matrix = Expr { node: Node::Name("gl_ModelViewProjectionMatrix".to_owned()), kind: Kind::Mat4 };
        self.shader.positioned = true;
        let vertex = Expr { node: Node::Name("i.gl_Vertex".to_owned()), kind: Kind::Vec4 };
        Ok(Expr { node: Node::Binary(Operator::Multiply, Box::new(matrix), Box::new(vertex)), kind: Kind::Vec4 })
    }

    /// 後ろに成分の取り出しを書ける式。
    pub(crate) fn postfix(&mut self, depth: u8) -> Result<Expr, Refused> {
        let mut value = self.primary(depth)?;
        while self.eat(b".") {
            let vector = value.kind.is_vector();
            let picked = swizzle(&self.word()?, value.kind.components()).filter(|_| vector).ok_or(Refused::Invalid)?;
            let kind = Kind::sized(value.kind, picked.len()).ok_or(Refused::Invalid)?;
            value = Expr { node: Node::Pick(Box::new(value), picked), kind };
        }
        Ok(value)
    }
}
