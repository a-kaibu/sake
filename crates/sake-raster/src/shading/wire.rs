//! 線と点、辺だけの塗り方の三角形の辺の線。実機 (guest/d3d11wire.golden・d3d11wire2.golden・d3d11topology.golden・d3d11topology2.golden):
//! - 線の光らせる画素は Direct3D 9 の線と同じ規則。切った多角形の切り口の辺は描かず、三角形の三つの辺を、それぞれ範囲の端で切って描く。
//! - 辺は (第 1 → 第 2)、(第 2 → 第 3)、(第 3 → 第 1) の順に描く (深さの試しがあれば、重なる画素は先の辺が残る)。値は両端の間で、長い向きだけに遠近を戻して補間する。
//! - 線と点の並びの線と点は、捨てる向きと塗り方によらず、いつも表。
//! - 向きは三角形の向き。面積の無い三角形は裏 (反時計回り) として扱う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::math;
use super::bias::Bias;
use super::mesh::{self, Corner, Cull, Face, Facing, Point, Spot, Viewport};
use smallvec::SmallVec;
use super::mesh::Faces;
use crate::drawing::{Outline, Plane};
use crate::fixed3d::Line;
use crate::single::trunc_i32;

/// 三角形の塗り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum FillMode {
    /// 面を塗る。
    Solid,
    /// 辺の線だけを描く (D3D11_FILL_WIREFRAME)。
    Edges,
}

/// 頂点の番号の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Shape {
    /// 三つずつの三角形。
    Triangles(FillMode),
    /// 二つずつの線。
    Lines,
    /// 一つずつの点。
    Points,
}

/// 画素ごとの覆い: 三角形の内側か、線か、点。
#[derive(Clone, Copy, Debug)]
pub(super) enum Cover {
    /// 三角形の内側。
    Area(Outline),
    /// 線。
    Edge(Line),
    /// 一つの画素 (列、行)。
    Dot([u16; 2]),
}

/// 面の一辺の画素の数の上限。
const MOST: u16 = u16::MAX;

impl Cover {
    /// 行 `row` の、幅 `width` の面の中の覆う画素の列の範囲。
    ///
    /// # 契約
    /// - 後: 覆う画素がちょうど入る範囲 @test(a_row_of_a_line_is_one_run) @test(sake::guests d3d11wire::the_default_host_matches_windows)
    pub(super) fn span(&self, row: i64, width: i64) -> std::ops::Range<i64> {
        match self {
            Cover::Area(outline) => outline.span(row, width),
            Cover::Edge(line) => {
                let (Ok(y), Ok(width)) = (u16::try_from(row), u16::try_from(width.clamp(0, i64::from(MOST)))) else { return 0..0 };
                let [across, down] = line.reach(width, MOST);
                if !down.contains(&y) {
                    return 0..0;
                }
                let lit = |x: &u16| line.lights(*x, y);
                let Some(first) = across.clone().find(lit) else { return 0..0 };
                let end = across.clone().rev().find(lit).map(|last| i64::from(last).saturating_add(1)).absent(Absent::NotFound, 0);
                i64::from(first)..end
            }
            Cover::Dot([x, y]) => {
                if row == i64::from(*y) && i64::from(*x) < width { i64::from(*x)..i64::from(*x).saturating_add(1) } else { 0..0 }
            }
        }
    }

    /// 高さ `height` の面の中の、覆いの掛かりうる行。
    ///
    /// # 契約
    /// - 後: 覆う画素のある行を全て含む範囲 @test(a_row_of_a_line_is_one_run)
    pub(super) fn rows(&self, height: i64) -> std::ops::Range<i64> {
        match self {
            Cover::Area(outline) => outline.rows(height),
            Cover::Edge(line) => {
                let Ok(height) = u16::try_from(height.clamp(0, i64::from(MOST))) else { return 0..0 };
                let [_, down] = line.reach(MOST, height);
                i64::from(down.start)..i64::from(down.end)
            }
            Cover::Dot([_, y]) => i64::from(*y).min(height)..i64::from(*y).saturating_add(1).min(height),
        }
    }
}

/// 端の順の二つの点を、範囲の端で切る。全てが外なら `None`。
fn clipped(mut ends: [Point; 2], sides: std::ops::Range<usize>) -> Option<[Point; 2]> {
    for side in sides {
        let [from, to] = &ends;
        let depth = |point: &Point| point.depths.get(side).copied().absent(Absent::PastEnd, 0.0);
        ends = match (depth(from) < 0.0, depth(to) < 0.0) {
            (true, true) => return None,
            (true, false) => [to.cut(from, side), to.clone()],
            (false, true) => [from.clone(), from.cut(to, side)],
            (false, false) => ends,
        };
    }
    Some(ends)
}

/// 二つの端の線の覆いと平面。値は長い向きだけに変わる。
fn stroke([from, to]: [&Spot; 2], clockwise: bool) -> Option<Face> {
    let places = [from, to].map(|spot| spot.grid.map(|at| at / 256.0));
    let [[x0, y0], [x1, y1]] = places;
    let line = Line::between([x0, y0], [x1, y1])?;
    // 二つの端と、始まりから短い向きに 1 画素離れた点の平面は、長い向きだけに傾く。
    let wide = (x0 - x1).abs() >= (y0 - y1).abs();
    let aside = if wide { [x0, y0 + 1.0] } else { [x0 + 1.0, y0] };
    let corners = [[x0, y0], [x1, y1], aside];
    let twice = (x1 - x0) * (aside[1] - y0) - (y1 - y0) * (aside[0] - x0);
    if twice == 0.0 {
        return None;
    }
    // 平面は面積が正の順の三点で作る。
    let plane = |[first, second]: [f32; 2]| {
        let values = [first, second, first];
        let [a, b, c] = corners;
        if twice > 0.0 { Plane::new([a, b, c], twice, values) } else { Plane::new([a, c, b], -twice, [first, first, second]) }
    };
    let flat = from.inverse == 1.0 && to.inverse == 1.0;
    Some(Face {
        outline: Cover::Edge(line),
        inverse: (!flat).then(|| plane([from.inverse, to.inverse])),
        depth: plane([from.depth, to.depth]),
        values: (0..from.values.len())
            .map(|at| plane([from, to].map(|spot| math::real(spot.values.get(at).copied().absent(Absent::PastEnd, 0.0).to_bits()))))
            .collect(),
        clockwise,
    })
}

/// 線と点を切る端の番号。
const fn sides(clips: bool) -> std::ops::Range<usize> {
    if clips { 0..6 } else { 2..6 }
}

/// 二つの頂点 `ends` を結ぶ線。値の向きは `clockwise` (線と点はいつも表)。
///
/// # 契約
/// - 拒む: 全てが範囲の外か、位置が数でないか、何も光らせないなら `None`
/// - 後: 冒頭の規則の線 @test(sake::guests d3d11topology::the_default_host_matches_windows) @test(sake::guests d3d11topology2::the_default_host_matches_windows)
pub(super) fn segment(ends: [&Corner<'_>; 2], view: &Viewport, clips: bool, clockwise: bool) -> Option<Face> {
    let points = ends.map(Point::of);
    if points.iter().flat_map(|point| point.depths).any(f32::is_nan) {
        return None;
    }
    let [from, to] = clipped(points, sides(clips))?;
    let ends = [Spot::of(&from, view), Spot::of(&to, view)];
    let [from, to] = &ends;
    stroke([from, to], clockwise)
}

/// 頂点 `at` の点。
///
/// # 契約
/// - 拒む: 範囲の外か、位置が数でないか、画素が面の左か上の外なら `None`
/// - 後: 丸めた位置を切り上げた値の一つ手前の画素 @test(sake::guests d3d11topology::the_default_host_matches_windows)
pub(super) fn dot(at: &Corner<'_>, view: &Viewport, clips: bool, clockwise: bool) -> Option<Face> {
    let point = Point::of(at);
    if point.position.last().is_some_and(|w| *w <= 0.0) || !sides(clips).all(|side| point.depths.get(side).is_some_and(|depth| *depth >= 0.0)) {
        return None;
    }
    let spot = Spot::of(&point, view);
    let [across, down] = spot.grid.map(|at| trunc_i32((at / 256.0).ceil()).saturating_sub(1));
    let Ok(x) = u16::try_from(across) else { return None };
    let Ok(y) = u16::try_from(down) else { return None };
    let flat = |value: f32| Plane::new([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], 1.0, [value; 3]);
    Some(Face {
        outline: Cover::Dot([x, y]),
        inverse: (spot.inverse != 1.0).then(|| flat(spot.inverse)),
        depth: flat(spot.depth),
        values: spot.values.iter().map(|value| flat(math::real(value.to_bits()))).collect(),
        clockwise,
    })
}

/// 頂点 `corners` の三角形の辺の線。
///
/// # 契約
/// - 拒む: 向きが `cull` か、位置が数でなければ空
/// - 後: 冒頭の規則の線。手前と奥は `clips` のときだけ切る @test(sake::guests d3d11wire::the_default_host_matches_windows) @test(sake::guests d3d11wire2::the_default_host_matches_windows)
pub(super) fn edges(corners: &[Corner<'_>; 3], view: &Viewport, cull: Cull, clips: bool) -> Faces {
    let points = corners.each_ref().map(Point::of);
    if points.iter().flat_map(|point| point.depths).any(f32::is_nan) {
        return Faces::new();
    }
    let sides = sides(clips);
    let [a, b, c] = points;
    let cut: SmallVec<[[Spot; 2]; 3]> = [[a.clone(), b.clone()], [b, c.clone()], [c, a]]
        .into_iter()
        .filter_map(|ends| clipped(ends, sides.clone()))
        .map(|[from, to]| [Spot::of(&from, view), Spot::of(&to, view)])
        .collect();
    // 向きは、塗る三角形の向き。面積が無く塗る三角形の無いものは裏。
    let solid = mesh::faces(corners, view, Facing { cull: Cull::None, clips, bias: &Bias::default(), fill: FillMode::Solid });
    let clockwise = solid.first().is_some_and(|face| face.clockwise);
    if cull == (if clockwise { Cull::Clockwise } else { Cull::Counter }) {
        return Faces::new();
    }
    cut.iter().filter_map(|[from, to]| stroke([from, to], clockwise)).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Cover, Line};

    proptest! {
        #[test]
        fn a_row_of_a_line_is_one_run(ends in prop::array::uniform4(0u32..4096), row in 0i64..16) {
            let [x0, y0, x1, y1] = ends.map(|at| super::math::from_uint(at) / 256.0);
            if let Some(line) = Line::between([x0, y0], [x1, y1]) {
                let cover = Cover::Edge(line);
                let span = cover.span(row, 16);
                let lit: Vec<i64> = (0..16u16).filter(|x| u16::try_from(row).is_ok_and(|y| line.lights(*x, y))).map(i64::from).collect();
                prop_assert_eq!(span.collect::<Vec<_>>(), lit.clone());
                prop_assert!(lit.is_empty() || cover.rows(16).contains(&row));
            }
        }
    }
}
