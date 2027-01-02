//! 伸縮や端数の平行移動のある世界の変換の下の GM_ADVANCED の DC へ、1 画素のペンか PS_NULL で描くときの写し方。
//!
//! 図形は点を 28.4 のまま写して、同じ写像で記録したパスを描くのと同じ画素になる。`Rectangle` の枠は、写した角を画素へ切り上げた
//! 箱の縁を通る (CI の Windows の guest/gmworld.golden)。

use sake_raster::gdi::figure::Spot;
use sake_raster::gdi::map::{Bits, Graphics};
use sake_raster::gdi::plane::{Corners, Plane};
use sake_winapi::step::Halt;

use super::sink::Paper;
use crate::clipping::Table;
use crate::stroke::{PenDraw, pen_draw};
use crate::surface::Area;

/// 世界の写し方で描く面の、点の写し方と選んでいるペン。
pub(super) struct Worldly {
    /// 点を 28.4 のまま写す写し方。
    pub(super) plane: Plane,
    /// 選んでいるペン。
    pub(super) pen: PenDraw,
    /// 世界の変換が平行移動だけか。
    translation: bool,
}

impl Worldly {
    /// `LineTo` の端の 28.4 の点。平行移動だけの世界の変換では画素へ切り捨て、伸縮があればそのまま引く (CI の Windows の
    /// guest/gmtie.golden と guest/gmworld.golden)。パスの `StrokePath` はどちらもそのまま引く。
    ///
    /// # 契約
    /// - 後: 上の通り @test(crate::outline::world::tests::a_translated_line_starts_on_whole_pixels)
    pub(super) const fn line_end(&self, spot: Spot) -> Spot {
        line_end(self.translation, spot)
    }
}

/// [`Worldly::line_end`]。
const fn line_end(translation: bool, (x, y): Spot) -> Spot {
    if translation { (x & !15, y & !15) } else { (x, y) }
}

/// 面 `paper` がこの写し方の面なら [`Worldly`]: 回転も傾けも無い世界の変換があり、ページの写像が伸びない GM_ADVANCED の DC で、ペンが
/// PS_NULL か、太らない化粧ペン。ページの写像が伸びる DC は測っていないので当たらない。
///
/// # Errors
///
/// 描けないペン。
pub(super) fn worldly(table: &mut dyn Table, paper: &Paper, bits: Bits) -> Result<Option<Worldly>, Halt> {
    let map = paper.target().dc.place().map();
    if map.graphics() != Graphics::Advanced || !map.worldly() || !map.upright() || !map.page_unscaled() {
        return Ok(None);
    }
    let pen = pen_draw(table, paper.dc(), paper.target())?;
    let thickened = !pen.null() && pen.width == 1 && map.stretches_across();
    let thin = pen.tip.is_none() && !pen.magnified && (pen.null() || (pen.cosmetic() && !thickened));
    let [across, _, _, down, _, _] = map.world();
    let translation = across.to_bits() == 1.0_f32.to_bits() && down.to_bits() == 1.0_f32.to_bits();
    Ok(thin.then(|| Worldly { plane: Plane::of(map, bits), pen, translation }))
}

/// 1/16 画素の値を画素へ切り上げる。
const fn ceiled(sixteenths: i64) -> i64 {
    sixteenths.saturating_add(15) >> 4
}

/// `Rectangle` の装置の箱 (右と下の縁の画素を含む半開の四角): 対角の二点を 28.4 へ写して画素へ切り上げた角を、両端とも含む。
///
/// # 契約
/// - 後: 左と上は写した点の小さい方の切り上げ、右と下は大きい方の切り上げの一つ先
///   @test(crate::outline::world::tests::the_box_holds_the_pixels_of_the_ceiled_corners)
pub(super) fn covered(plane: &Plane, Corners(from, to): Corners) -> Area {
    let [(x0, y0), (x1, y1)] = [plane.spot(from), plane.spot(to)];
    Area {
        left: ceiled(x0.min(x1)),
        top: ceiled(y0.min(y1)),
        right: ceiled(x0.max(x1)).saturating_add(1),
        bottom: ceiled(y0.max(y1)).saturating_add(1),
    }
}

#[cfg(test)]
mod tests;
