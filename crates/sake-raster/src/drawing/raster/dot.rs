//! Direct3D 9 の点の画素。四角の覆う画素は [`crate::fixed3d::cover::point`] の規則。
//!
//! CI の Windows の描画装置 (guest/d3d9dots.golden): 大きさは上限と下限の順に止める。1 以下なら 1 画素の点で、中心が面の左か上の外なら何も
//! 描かない。1 より大きければ、中心を囲む四角の覆う画素を、中心が面の外でも描く。

use crate::fixed3d::cover::point;
use crate::fixed3d::vertex::PointSize;
use crate::geom::{Rect, Size};

/// 点の大きさ。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    /// 下限と上限で止めた大きさ。
    size: f32,
}

impl Dot {
    /// 大きさ `size` (D3DRS_POINTSIZE) を下限 `least` と上限 `most` で止めた点。
    ///
    /// # 契約
    /// - 拒む: 数でない値か、下限が上限より大きければ `None`
    /// - 後: 上限、下限の順に止めた大きさ @test(the_drawn_pixels_are_the_measured_ones) @test(sake::guests d3d9dots::the_default_host_matches_windows)
    #[must_use]
    pub fn new(size: f32, [least, most]: [f32; 2]) -> Option<Self> {
        let known = [size, least, most].iter().all(|value| value.is_finite()) && least <= most;
        known.then(|| Dot { size: size.min(most).max(least) })
    }

    /// 中心 `place` の点の、大きさ `surface` の面で覆う画素。
    ///
    /// # 契約
    /// - 拒む: 覆う画素が無ければ `None`
    /// - 後: 面の中の矩形 @test(the_drawn_pixels_are_the_measured_ones) @test(dots_stay_inside_and_near)
    #[must_use]
    pub fn covers(self, [x, y]: [f32; 2], Size { width, height }: Size<u16>) -> Option<Rect<u32>> {
        let drawn = self.size.max(1.0);
        if drawn <= 1.0 && (x < 0.0 || y < 0.0) {
            return None;
        }
        let size = PointSize { raw: drawn, drawn };
        let [across, down] = [point(x, size, 0..width), point(y, size, 0..height)];
        (!across.is_empty() && !down.is_empty()).then(|| Rect { left: across.start.into(), top: down.start.into(), right: across.end.into(), bottom: down.end.into() })
    }
}

#[cfg(test)]
mod tests;
