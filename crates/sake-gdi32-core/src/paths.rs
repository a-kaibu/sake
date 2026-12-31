//! DC のパスの記録と、できたパスを読む関数 (guest/gdipath.golden と guest/x64path.golden)。
//!
//! 記録は線と図形の関数と MoveToEx が足す。パスの持ち方は [`sake_raster::gdi::path`]。

pub mod calls;
pub mod drawing;
pub mod using;

use sake_raster::gdi::path::Bracket;
use sake_winapi::args::Hdc;

use crate::dc::Dcs;

/// DC のパスを持つ表。DC でないハンドルには `None`。
pub trait Paths: Dcs {
    /// DC のパス。
    fn path(&self, dc: Hdc) -> Option<&Bracket>;

    /// 書き換える DC のパス。
    fn path_mut(&mut self, dc: Hdc) -> Option<&mut Bracket>;
}
