//! 囲む色が一色の道のグラデーションの筆の画素の色 (guest/gdippgf.golden・gdippgs.golden・gdippgt.golden)。

use std::ops::Range;

use sake_geom::Point as Pixel;
use sake_num::{Absent, OrAbsent as _};
use sake_vector::real::Real;

use crate::Point;
use crate::blend::Blend;
use crate::path_gradient::{CLAMP, PathGradient};

#[cfg(test)]
mod tests;

/// 色の表の段の数の最大。これより大きい筆は引き受けない。
const LONGEST: i32 = 1 << 16;

/// 中心と辺の二点を結ぶ三角形の、画素を塗るための形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wedge {
    /// 辺の始まり (1/16 画素へ丸めた値)。
    near: Point,
    /// 辺の終わり。
    far: Point,
}

/// 画素ごとの色を引ける形にした筆。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Radial {
    /// 中心 (1/16 画素へ丸めた値)。
    center: Point,
    /// 辺ごとの三角形。
    wedges: Vec<Wedge>,
    /// 色の段の数。
    steps: Real,
    /// 中心から外への段ごとの、不透明度を掛けた色。
    colors: Vec<u32>,
}

/// 切り上げた整数。
fn ceiled(value: Real) -> i32 {
    value.minus().floored().saturating_neg()
}

/// 1/16 画素へ、半分を足して切り下げて丸めた点。
fn snapped(point: Point) -> Point {
    let snap = |value: Real| Real::from_int((value * Real::of(16.0) + Real::of(0.5)).floored()) / Real::of(16.0);
    Point { x: snap(point.x), y: snap(point.y) }
}

/// 変換・混ぜ方・倍率・光の強さの指定が既定で、塗り方が Clamp の、点の並びから作った筆 (ほかの形は測っていない)。
pub(super) fn plain(brush: &PathGradient) -> bool {
    brush.matrix.is_identity()
        && brush.blend == Blend::One(Real::ONE)
        && brush.gamma == 0
        && brush.focus.iter().all(|scale| scale.is_zero())
        && brush.wrap == CLAMP
        && brush.outline.len() >= 3
}

/// ARGB の色の、不透明度を掛けた単精度の四つの値 (不透明度, 赤, 緑, 青)。
pub(super) fn weighted(color: u32) -> [Real; 4] {
    let [blue, green, red, alpha] = color.to_le_bytes().map(|part| Real::from_int(i32::from(part)));
    [alpha, red * alpha / Real::of(255.0), green * alpha / Real::of(255.0), blue * alpha / Real::of(255.0)]
}

/// 中心の色から外の色までの `steps + 2` 段の色。
fn ramp(center: u32, around: u32, steps: i32) -> Vec<u32> {
    let (from, to) = (weighted(center), weighted(around));
    let step = Real::ONE / Real::from_int(steps);
    let mut at = Real::ZERO;
    let mut colors = Vec::new();
    for _ in 0..steps.saturating_add(2) {
        let share = at.smaller(Real::ONE);
        let mixed = |from: Real, to: Real| {
            // 二つの色の間なので 0 から 255 に入る。
            let [low, ..] = ((to - from) * share + from + Real::of(0.5)).floored().to_le_bytes();
            low
        };
        let ([alpha, red, green, blue], [last_alpha, last_red, last_green, last_blue]) = (from, to);
        let [alpha, red, green, blue] = [mixed(alpha, last_alpha), mixed(red, last_red), mixed(green, last_green), mixed(blue, last_blue)];
        colors.push(u32::from_le_bytes([blue, green, red, alpha]));
        at = at + step;
    }
    colors
}

impl Wedge {
    /// 行 `y` で塗る列の範囲。左の端と右の端を切り上げる。行に掛からなければ `None`。
    fn span(&self, center: Point, y: Real) -> Option<Range<i32>> {
        let corners = [(center, self.near), (self.near, self.far), (self.far, center)];
        let mut found = [None; 2];
        for (from, to) in corners {
            let crosses = from.y.at_most(y) && y.below(to.y) || to.y.at_most(y) && y.below(from.y);
            if crosses {
                let column = from.x + (to.x - from.x) * (y - from.y) / (to.y - from.y);
                let [first, second] = &mut found;
                if first.is_none() {
                    *first = Some(column);
                } else {
                    *second = Some(column);
                }
            }
        }
        let [first, second] = found;
        let (first, second) = (first?, second?);
        Some(ceiled(first.smaller(second))..ceiled(first.larger(second)))
    }

    /// 画素 `at` の、中心 0 から辺 1 への割合。
    fn share(&self, center: Point, at: Point) -> Real {
        let (base, edge) = (Point { x: self.near.x - center.x, y: self.near.y - center.y }, Point { x: self.far.x - self.near.x, y: self.far.y - self.near.y });
        let gap = Point { x: center.x - at.x, y: center.y - at.y };
        let slope = edge.x * gap.y - edge.y * gap.x;
        if slope.is_zero() {
            return Real::ZERO;
        }
        let along = (base.x * gap.y - base.y * gap.x).minus() / slope;
        let (wide, tall) = (edge.x * along + base.x, edge.y * along + base.y);
        let share = if tall.abs().below(wide.abs()) {
            gap.x.minus() / wide
        } else if tall.is_zero() {
            Real::ZERO
        } else {
            gap.y.minus() / tall
        };
        share.larger(Real::ZERO).smaller(Real::ONE)
    }
}

impl Radial {
    /// 筆 `brush` の引ける形。点の並びから作り、囲む色が一色で、変換・混ぜ方・倍率・光の強さの指定が既定で、塗り方が
    /// Clamp でなければ `None` (ほかの形は測っていない)。
    ///
    /// # 契約
    /// - 後: 引ける筆なら、中心の色から囲む色への `ceil(2 × 対角線)` 段の色 @proptest(sake_gdiplus_rules::paint::radial::tests::the_center_takes_its_color_and_outside_stays_clear)
    #[must_use]
    pub fn new(brush: &PathGradient) -> Option<Radial> {
        let around = brush.surround.first()?;
        let uniform = brush.surround.iter().all(|color| color == around);
        if !uniform || !plain(brush) {
            return None;
        }
        let [_, _, wide, tall] = brush.rect;
        let diagonal = (wide * wide + tall * tall).root();
        let twice = diagonal + diagonal;
        let steps = ceiled(twice);
        if !(1..=LONGEST).contains(&steps) {
            return None;
        }
        let points: Vec<Point> = brush.outline.iter().map(|point| snapped(*point)).collect();
        let following = points.iter().skip(1).chain(points.first());
        let wedges = points.iter().zip(following).map(|(near, far)| Wedge { near: *near, far: *far }).collect();
        Some(Radial { center: snapped(brush.center), wedges, steps: Real::from_int(steps), colors: ramp(brush.color, *around, steps) })
    }

    /// 画素 `pixel` の、不透明度を掛けた色。どの三角形にも入らなければ 0。重なる所は後の辺の三角形。
    ///
    /// # 契約
    /// - 後: 上の説明の色 @proptest(sake_gdiplus_rules::paint::radial::tests::the_center_takes_its_color_and_outside_stays_clear)
    #[must_use]
    pub fn at(&self, pixel: Pixel<u32>) -> u32 {
        let (Ok(column), Ok(row)) = (i32::try_from(pixel.x), i32::try_from(pixel.y)) else { return 0 };
        let point = Point { x: Real::from_int(column), y: Real::from_int(row) };
        let Some(wedge) = self.wedges.iter().rev().find(|wedge| wedge.span(self.center, point.y).is_some_and(|span| span.contains(&column))) else { return 0 };
        let index = (wedge.share(self.center, point) * self.steps + Real::of(0.5)).floored();
        usize::try_from(index).ok().and_then(|index| self.colors.get(index)).copied().absent(Absent::PastEnd, 0)
    }
}
