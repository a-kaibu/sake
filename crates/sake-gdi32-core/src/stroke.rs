//! 線と図形の輪郭をペンで引くことと、走査した中をブラシで塗ること。
//!
//! 細いペンは画素の線、太いペンは輪郭を太らせた輪の塗り。

mod pen;
mod rows;
#[cfg(test)]
mod tests;
mod trace;

pub use pen::{Pen as Shaped, PenDraw, line_tip, mapped_tip, pen_draw};
pub use rows::{Mixing, halved, inside_rows};
pub use trace::{Tracer, geometric_nib, inside_diameter, nib, pen_frame, shape_frame, uncut_case};

use sake_ordered::BTreeSet;
use sake_core::end::Broken;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::canvas::{Canvas, Target};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::tools::Brush;

/// 一つの描画が借りるもの: 描く先の DC と、その画素を持つ表とゲストのメモリ。
pub struct Board<'a, 'g> {
    /// ビットマップ・ペン・ブラシの表とウィンドウの面。
    pub canvas: &'a mut dyn Canvas,
    /// DIB の画素があるゲストのメモリ。
    pub guest: &'a mut Guest<'g>,
    /// 描く先の DC のハンドル。
    pub dc: Hgdi,
    /// 描く先。
    pub target: &'a Target,
    /// この描画で灯した画素。不透明の点線の消える画素は、同じ描画で灯った画素を塗らない (guest/polydraw.golden の overlap)。
    pub lit: BTreeSet<(i64, i64)>,
}

impl Board<'_, '_> {
    /// DC が選んでいるブラシ。
    pub(crate) fn brush(&self) -> Result<Brush, Halt> {
        self.canvas.brush_on(&self.target.dc, self.target.dc.brush).ok_or(broken("DC のブラシが無い"))
    }
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 内部の不変条件の違反。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}
