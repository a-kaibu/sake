//! レイヤー (PushLayer と PopLayer) の覆う割合と、下の画素への重ね方 (guest/d2dlayer.golden)。
//!
//! 積むときは描ける範囲を透けた黒にして、中身をそこへ描く。外すときに、濃さのバイト、覆う割合の順に掛けて、積む前の画素へ重ねる。
//! 覆う割合は一画素の 64 の点の数 n から (n * 1020 + 127) >> 8 で、塗る図形の割合 (128 を足す) とは丸めが違う。

use sake_geom::Point;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::blend::{over, scaled};
use super::cover::Edges;
use super::figure::{Figure, Outline};
use super::image::{Area, Image};
use super::matrix::{Matrix, product};
use super::paint::Canvas;
use super::scan::{Mask, reach};
use crate::Refusal;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 塗る図形の覆う割合 `filled` (64 の点の数から求めたバイト) の、レイヤーの覆う割合。
///
/// # 契約
/// - 後: 点の数 n の (n * 1020 + 127) >> 8 @kani(d2d_layer_levels)
#[must_use]
pub fn coverage(filled: u8) -> u8 {
    let points = u32::from(filled).saturating_mul(64).saturating_add(127) / 255;
    let [_, level, ..] = points.saturating_mul(1020).saturating_add(127).to_le_bytes();
    level
}

/// 積んだレイヤーの、覆う形と濃さ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Layer {
    /// 描く画素の範囲。
    pub area: Area,
    /// 覆う形。`None` は範囲の全て。
    pub mask: Option<Mask>,
    /// 濃さのバイト。
    pub opacity: u8,
}

impl Layer {
    /// 画素 `at` を覆う割合。
    ///
    /// # 契約
    /// - 後: 覆う形があればその割合 ([`coverage`])、無ければ 255 @test(sake::guests d2dlayer::the_default_host_matches_windows)
    fn level(&self, at: Point<u32>) -> u8 {
        match &self.mask {
            Some(mask) => coverage(mask.level(at)),
            None => 255,
        }
    }

    /// 中身を描いた `image` を、積む前の画素 `saved` に重ねた画素にする。
    ///
    /// # 契約
    /// - 後: 範囲の外は `saved`、中は中身に濃さと覆う割合を掛けて `saved` に重ねた画素 @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub fn finish(&self, image: &mut Image, saved: &Image) {
        let drawn = core::mem::replace(image, saved.clone());
        for (x, y) in self.area.places() {
            let at = Point { x, y };
            let level = self.level(at);
            if let (Some(color), Some(below)) = (drawn.color(at), saved.color(at)) {
                image.paint(at, over(scaled(scaled(color, self.opacity), level), below));
            }
        }
    }
}

impl Canvas {
    /// 中身の範囲 `bounds` (この決まりの座標) と、覆う図形 `mask` (図形と、この決まりの座標へ移す行列) と、濃さのバイト `opacity` のレイヤー。
    ///
    /// # 契約
    /// - 拒む: [`Figure::polygons`] の断る遠い形は `WideDrawing`
    /// - 後: 覆う形は二つの両方の中。どちらも無ければ描ける範囲の全て。幅か高さの無い範囲は何も覆わない @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub fn layer(&self, bounds: Option<Edges>, mask: Option<(&Figure, Matrix)>, opacity: u8) -> Result<Layer, Refusal> {
        let sampling = self.sampling();
        let covered = |polygons: &[Vec<_>]| reach(polygons, sampling).map(|area| area.intersect(self.area)).absent(Absent::Empty, Area { left: 0, top: 0, right: 0, bottom: 0 });
        // 覆う図形があれば、中身の範囲は図形を切るのに使い、塗るのは切った図形だけ。
        let (polygons, winding) = match (mask, bounds) {
            (None, None) => return Ok(Layer { area: self.area, mask: None, opacity }),
            (Some((figure, place)), None) => (figure.polygons(product(place, self.matrix), self.smooth, self.pixels)?, figure.winding),
            (Some((figure, place)), Some(bounds)) => {
                if figure.within(place, self.matrix, bounds)? {
                    (figure.polygons(product(place, self.matrix), self.smooth, self.pixels)?, figure.winding)
                } else {
                    (figure.cut(bounds, place).polygons(self.matrix, self.smooth, self.pixels)?, figure.winding)
                }
            }
            (None, Some(bounds)) => (Figure::of(Outline::rectangles(&[bounds])).polygons(self.matrix, self.smooth, self.pixels)?, true),
        };
        let area = covered(&polygons);
        let mask = Some(Mask::new(&polygons, winding, sampling, area));
        Ok(Layer { area, mask, opacity })
    }
}
