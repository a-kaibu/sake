//! レイヤーの覆う図形と中身の範囲: 図形が範囲に収まるかと、収まらない図形の切り方 (guest/d2dlayer.golden)。

use crate::cover::{Edges, moved, raised};
use crate::image::Area;
use crate::matrix::Matrix;
use crate::real::Real;
use crate::strip::kept_within;
use crate::Refusal;
use super::{Figure, Outline, Point};

#[cfg(test)]
mod tests;

/// 点の並びを囲む左、上、右、下。
///
/// # 契約
/// - 後: どの点も中にある最小の組。点が無ければ中身の無い組 @test(sake_vector::a_box_holds_its_points)
fn around(points: impl Iterator<Item = Point>) -> Edges {
    let far = Real::of(f32::INFINITY);
    points.fold([far, far, -far, -far], |[left, top, right, bottom], [x, y]| {
        [left.smaller(x), top.smaller(y), right.larger(x), bottom.larger(y)]
    })
}

/// 点が全て範囲の中か。
///
/// # 契約
/// - 後: 全ての点が縁の上か内側なら `true` @test(sake_vector::a_box_holds_its_points)
fn inside([left, top, right, bottom]: Edges, mut points: impl Iterator<Item = Point>) -> bool {
    points.all(|[x, y]| left.at_most(x) && x.at_most(right) && top.at_most(y) && y.at_most(bottom))
}

impl Figure {
    /// 図形の変換と `place` で移した輪郭。
    ///
    /// # 契約
    /// - 後: 部分ごとに、内側の変換から順に掛けた輪郭 @test(sake::guests d2dlayer::the_default_host_matches_windows)
    fn placed(&self, place: Matrix) -> impl Iterator<Item = Outline> {
        self.parts.iter().map(move |(outline, stages)| {
            stages.iter().chain(core::iter::once(&place)).fold(outline.clone(), |outline, matrix| outline.through(*matrix))
        })
    }

    /// `place` と `world` で移した図形が、`world` で移した中身の範囲 `bounds` に収まり、切らずに塗るか。
    ///
    /// # 契約
    /// - 拒む: 端の点は全て中で、制御点だけが外なら `MaskHull`
    /// - 後: `world` が傾けるか回すなら `false`。他は全ての点が中なら `true`、端の点が外にあれば `false` @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub(crate) fn within(&self, place: Matrix, world: Matrix, [left, top, right, bottom]: Edges) -> Result<bool, Refusal> {
        let [_, xy, yx, ..] = world;
        if !(xy.equals(Real::ZERO) && yx.equals(Real::ZERO)) {
            return Ok(false);
        }
        let content = around([[left, top], [right, bottom]].into_iter().map(|point| moved(world, point)));
        let shapes: Vec<Outline> = self.placed(place).map(|outline| outline.through(world)).collect();
        if inside(content, shapes.iter().flat_map(Outline::points)) {
            return Ok(true);
        }
        let ends = shapes.iter().flat_map(Outline::filled).flat_map(|contour| {
            core::iter::once(contour.start).chain(contour.pieces.iter().map(super::Piece::last))
        });
        if inside(content, ends) { Err(Refusal::MaskHull) } else { Ok(false) }
    }

    /// `world` で移した図形の輪郭を囲む画素の範囲。幅か高さが無ければ中身の無い範囲。
    ///
    /// # 契約
    /// - 後: 点を囲む縁を画素の外側へ切り上げ、切り下げた範囲。負の端は 0 @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub(crate) fn extent(&self, place: Matrix, world: Matrix) -> Area {
        let points = self.placed(place).flat_map(|outline| outline.through(world).points());
        let [left, top, right, bottom] = around(points);
        if !(left.below(right) && top.below(bottom)) {
            return Area { left: 0, top: 0, right: 0, bottom: 0 };
        }
        let low = |at: Real| at.floored().max(0).cast_unsigned();
        let high = |at: Real| raised(at).max(0).cast_unsigned();
        Area { left: low(left), top: low(top), right: high(right), bottom: high(bottom) }
    }

    /// `place` で移してから、中身の範囲 `bounds` で切った図形。
    ///
    /// # 契約
    /// - 後: 部分ごとに [`kept_within`] で切った輪郭 @test(sake::guests d2dlayer::the_default_host_matches_windows)
    pub(crate) fn cut(&self, bounds: Edges, place: Matrix) -> Figure {
        let parts = self.placed(place).map(|mut outline| {
            let curved = outline.curved();
            outline.contours = kept_within(outline.contours, bounds, curved);
            (outline, Vec::new())
        });
        Figure { parts: parts.collect(), winding: self.winding }
    }
}
