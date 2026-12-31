//! 式の後ろの、成分の取り出しと行列の列の読み出し。

use crate::Refused;
use crate::prelude;
use super::*;

impl Parser {
    /// 後ろに成分の取り出しを書ける式。
    pub(crate) fn postfix(&mut self, depth: u8) -> Result<Expr, Refused> {
        let mut value = self.primary(depth)?;
        loop {
            if value.kind.shape().is_some() && self.eat(b"[") {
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
        let (columns, rows) = value.kind.shape().ok_or(Refused::Invalid)?;
        // 書いた数の番号だけを読む。範囲の外は配列と同じくコンパイルに失敗する (guest/gl2deriv.golden)。
        let (Node::Literal(text), Kind::Int) = (&index.node, index.kind) else { return Err(Refused::Syntax) };
        let at = core::str::from_utf8(text).ok().and_then(|text| text.parse::<u8>().ok()).filter(|at| *at < columns).ok_or(Refused::Invalid)?;
        let kind = Kind::sized(Kind::Float, rows.into()).ok_or(Refused::Invalid)?;
        Ok(Expr { node: Node::Call(prelude::column(value.kind, at), vec![value]), kind })
    }
}
