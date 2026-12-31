//! 行列の列の読み出し。

use crate::Refused;
use crate::prelude;
use super::*;

impl Parser {
    /// 行列 `value` の、`[` の後の番号の列。
    pub(super) fn column(&mut self, value: Expr, depth: u8) -> Result<Expr, Refused> {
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
