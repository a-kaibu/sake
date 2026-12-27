//! 描く道具 (ペンとブラシ) と、作る関数。

pub mod brush;
pub mod calls;
pub mod pen;

pub use brush::Brush;
pub use pen::Pen;

use crate::dc::Hgdi;

/// 作る道具。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    /// ペン。
    Pen(Pen),
    /// ブラシ。
    Brush(Brush),
}

/// 処理の関数が借りる、道具を登録する表。
pub trait Tools {
    /// 道具を登録する。ハンドルが尽きれば `None`。
    fn add(&mut self, tool: Tool) -> Option<Hgdi>;

    /// 標準のオブジェクトの NULL_BRUSH。
    fn null_brush(&self) -> Hgdi;
}
