//! 配列の宣言の長さと、要素の指し方。読むのは、長さを整数の字で書いた一次元の配列。

use crate::Refused;
use crate::expression::DEPTH;
use crate::kind::Kind;
use crate::lower::invokes;
use crate::parse::Parser;
use crate::tokens::Version;
use crate::tree::{Expr, Node};
use crate::write::written;

/// 読む配列の要素の数の上限。
const LONGEST: u16 = 256;

/// 整数の書かれた数の値。
fn value(text: &[u8]) -> Option<u32> {
    let text = core::str::from_utf8(text).ok()?;
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(digits) => u32::from_str_radix(digits, 16).ok(),
        None if text.len() > 1 && text.starts_with('0') => u32::from_str_radix(text, 8).ok(),
        None => text.parse().ok(),
    }
}

impl Parser {
    /// 名前の後の `[N]`。無ければ配列でない。
    pub(crate) fn sized(&mut self) -> Result<Option<u16>, Refused> {
        if !self.eat(b"[") {
            return Ok(None);
        }
        let size = self.expression()?;
        self.expect(b"]")?;
        let Node::Literal(text) = &size.node else { return Err(Refused::Syntax) };
        if size.kind != Kind::Int {
            return Err(Refused::Invalid);
        }
        let length = value(text).and_then(|length| u16::try_from(length).ok()).filter(|&length| length <= LONGEST).ok_or(Refused::Translation)?;
        if length == 0 { Err(Refused::Invalid) } else { Ok(Some(length)) }
    }

    /// 配列の宣言の後に、初めの値が無いことを確かめる。1.10 は配列に初めの値を持てない。
    /// 1.20 の配列の組み立ては読まない。
    pub(crate) fn uninitialized(&mut self, constant: bool) -> Result<(), Refused> {
        let given = self.eat(b"=");
        match (given, constant) {
            (false, false) => Ok(()),
            (false, true) => Err(Refused::Invalid),
            (true, _) if self.version == Version::V110 => Err(Refused::Invalid),
            (true, _) => Err(Refused::Syntax),
        }
    }

    /// `[` からの要素の番号。定数の番号は字で書いたものだけを読み、範囲の外はコンパイルに失敗する。
    fn index(&mut self, length: u16, depth: u8) -> Result<Expr, Refused> {
        self.expect(b"[")?;
        let index = self.ternary(depth)?;
        self.expect(b"]")?;
        if index.kind != Kind::Int {
            return Err(Refused::Invalid);
        }
        let literal = |node: &Node| match node {
            Node::Literal(text) => value(text),
            Node::Name(_) | Node::Build(_) | Node::Call(..) | Node::Invoke(..) | Node::Columns(_) | Node::Componentwise(_) | Node::Pick(..) | Node::Element(..) | Node::Sample(..) | Node::Negate(_) | Node::Not(_) | Node::Select(..) | Node::Binary(..) => None,
        };
        // 負の番号も範囲の外。
        let below = if let Node::Negate(one) = &index.node { literal(&one.node).is_some_and(|at| at > 0) } else { false };
        let past = literal(&index.node).is_some_and(|at| at >= u32::from(length));
        if below || past {
            Err(Refused::Invalid)
        } else if literal(&index.node).is_none() && self.is_constant(&index) {
            Err(Refused::Syntax)
        } else {
            Ok(index)
        }
    }

    /// 式の中の配列の名前の後。要素か、1.20 の `.length()`。配列の全体は読まない。
    pub(crate) fn indexed(&mut self, array: String, kind: Kind, length: u16, depth: u8) -> Result<Expr, Refused> {
        if self.eat(b".") {
            let method = self.word()?;
            if method != b"length" || self.version == Version::V110 {
                return Err(Refused::Invalid);
            }
            self.expect(b"(")?;
            self.expect(b")")?;
            return Ok(Expr { node: Node::Literal(length.to_string().into_bytes()), kind: Kind::Int });
        }
        if !matches!(self.peek(), Some(crate::tokens::Token::Mark(mark)) if mark == b"[") {
            return Err(Refused::Syntax);
        }
        let index = self.index(length, depth)?;
        Ok(Expr { node: Node::Element(array, Box::new(index)), kind })
    }

    /// 代入の左辺の要素の、HLSL での書き方。呼び出しのある番号は読まない。
    pub(crate) fn place(&mut self, array: String, kind: Kind, length: u16) -> Result<String, Refused> {
        let index = self.index(length, DEPTH)?;
        if invokes(&index) {
            return Err(Refused::Syntax);
        }
        let mut out = String::new();
        written(&mut out, &Expr { node: Node::Element(array, Box::new(index)), kind });
        Ok(out)
    }
}
