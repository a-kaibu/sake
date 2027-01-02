//! 描く先の画素: どこにあるか、DC が描ける所、行の帯の読み書き。

mod band;
#[cfg(test)]
pub mod fake;
#[cfg(kani)]
mod proofs;
mod target;
#[cfg(test)]
mod tests;

pub use band::{band_of, read, write};
pub use target::{Pixels, Target, clipped, device_pixels, own_target, surface_bounds, target, undrawable};

use crate::brushing::Tile;
use crate::dc::Hgdi;
use crate::state::{Bitmap, DcState, Device, Dib};
use crate::tools::{Brush, Pen};
use crate::windowed::WindowSurfaces;

/// 描く先が借りる、ビットマップの表とウィンドウの面。
pub trait Canvas {
    /// 転送元の画素を読む置き場 (`StretchDIBits`・`BitBlt`)。
    fn scanned(&mut self) -> &mut crate::blt::Scanned;

    /// ハンドルのビットマップ。
    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap>;

    /// 書き換える装置のビットマップ。
    fn device_mut(&mut self, handle: Hgdi) -> Option<&mut Device>;

    /// 論理パレットの項目。
    fn palette(&self, handle: Hgdi) -> Option<&[u32]>;

    /// 模様のブラシの模様。
    fn tile(&self, handle: Hgdi) -> Option<&Tile>;

    /// DC の状態 `dc` で描くときの、選んでいるペン。
    fn pen_on(&self, dc: &DcState) -> Option<Pen>;

    /// DC の状態 `dc` で描くときのブラシ `handle`。
    fn brush_on(&self, dc: &DcState, handle: Hgdi) -> Option<Brush>;

    /// 書き換える DC の状態。
    fn state_mut(&mut self, handle: Hgdi) -> Option<&mut DcState>;

    /// ウィンドウの面。
    fn surfaces(&self) -> &WindowSurfaces;

    /// 書き換えるウィンドウの面。
    fn surfaces_mut(&mut self) -> &mut WindowSurfaces;

    /// DC が選んでいる DIB。
    fn selected_dib(&self, dc: &DcState) -> Option<&Dib> {
        match self.bitmap(dc.bitmap()?)? {
            Bitmap::Dib(dib) => Some(dib),
            Bitmap::Default | Bitmap::Device(_) | Bitmap::Artwork(_) => None,
        }
    }
}
