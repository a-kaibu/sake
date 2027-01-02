//! 輪郭を画素の格子に乗せ、塗れる図形にする。

use sake_geom::FillRule;
use sake_num::{Absent, OrAbsent as _};
use crate::cover::{moved, raised};
use crate::flat::{Mark, flattened};
use crate::matrix::{IDENTITY, Matrix, product};
use crate::strip::{diagonal, held, polygon, turned};
use crate::Refusal;
use crate::real::Real;
use super::{Contour, Outline, Piece, Point};

/// 直線だけの輪郭の点を置ける、画素の座標の大きさの限り。これより遠い線は、この縁で切る。
pub const GUARD: Real = Real::of(524_287.0);

/// 曲線の点を置ける、画素の座標の大きさの限り。
const REACH: Real = Real::of(8_388_608.0);

/// 画素の座標を 1/16 画素にする数。
pub(super) const GRID: Real = Real::of(16.0);

/// 一画素の半分の、1/16 画素の数。
const MIDDLE: Real = Real::of(8.0);

/// 画素の座標の点を 1/16 画素の格子に置く決まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Grid {
    /// 滑らかに塗る点: 半画素引いて切り上げ、7 を足す。
    Smooth,
    /// 滑らかに塗る、遠くで切った線の点: 切り上げて 1 を引く。
    SmoothCut,
    /// 画素ごとに塗る点: 真ん中を整数の画素として切り上げる。
    Whole,
    /// 画素ごとに塗る、半画素引いてある点: 切り上げる。
    Shifted,
}

impl Grid {
    /// 点 `point` の格子の点。
    ///
    /// # 契約
    /// - 後: 決まりごとに切り上げた点 @kani(d2d_grid_points) @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub(super) fn mark(self, point: Point) -> Mark {
        point.map(|at| match self {
            Grid::Smooth => raised(at * GRID - MIDDLE).saturating_add(7),
            Grid::SmoothCut => raised(at * GRID).saturating_sub(1),
            Grid::Whole => raised(at * GRID).saturating_sub(8),
            Grid::Shifted => raised(at * GRID),
        })
    }
}

/// 閉じた線の並び `points` の、一方の向き (`down` なら縦) が [`GUARD`] の中にある部分。
///
/// # 契約
/// - 拒む: 縁を横切る位置の計算があふれれば `WideDrawing`
/// - 後: 外の点を除き、縁を横切る所に点を足した並び @test(sake::guests d2dshape::the_default_host_matches_windows)
fn guarded(points: &[Point], down: bool) -> Result<Vec<Point>, Refusal> {
    let turned = |[x, y]: Point| if down { [y, x] } else { [x, y] };
    let mut kept = Vec::new();
    for (from, to) in points.iter().zip(points.iter().skip(1).chain(points.first())) {
        let ([a, u], [b, v]) = (turned(*from), turned(*to));
        let bounds = if a.below(b) { [-GUARD, GUARD] } else { [GUARD, -GUARD] };
        for bound in bounds {
            if a.smaller(b).below(bound) && bound.below(a.larger(b)) {
                let other = (u * (bound - b) - v * (bound - a)) / (a - b);
                if !other.is_finite() || !(a - b).is_finite() {
                    return Err(Refusal::WideDrawing);
                }
                kept.push(turned([bound, other]));
            }
        }
        if b.abs().at_most(GUARD) {
            kept.push(*to);
        }
    }
    Ok(kept)
}

/// 塗る図形。
#[derive(Clone, Debug, PartialEq, Eq, sake_save::Save)]
pub struct Figure {
    /// 変換する前の輪郭と、内側から順の変換。
    pub parts: Vec<(Outline, Vec<Matrix>)>,
    /// 巻き数が 0 でない所を塗るか。そうでなければ奇数の所を塗る。
    pub rule: FillRule,
}

impl Figure {
    /// 一つの輪郭の図形。
    #[must_use]
    pub fn of(outline: Outline) -> Figure {
        let rule = outline.rule;
        Figure { parts: vec![(outline, Vec::new())], rule }
    }

    /// 塗る先の画素の座標にある、線の縁の輪郭 `contours` を格子に置いた多角形。`smooth` なら滑らかに塗り、`seen` は塗る先の画素の幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 有限でないか、切る計算があふれるほど遠い点があれば `WideDrawing`
    /// - 後: 輪郭ごとの、曲線を線に分けた多角形。横も縦も [`GUARD`] を超える輪郭は先に線に分けて切る @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub fn traced(contours: Vec<Contour>, smooth: bool, seen: [u32; 2]) -> Result<Vec<Vec<Mark>>, Refusal> {
        let outline = Outline { contours, ..Outline::empty() };
        let stages = (&[][..], IDENTITY);
        let points = outline.points();
        let far = |down: bool| points.iter().any(|point| {
            let [along, _] = turned(*point, down);
            GUARD.below(along.abs())
        });
        if finite(&points) && far(false) && far(true) {
            return fenced(&outline, if smooth { Grid::SmoothCut } else { Grid::Whole });
        }
        let made = if beyond(&points, REACH) && !outline.curved() { straight(&outline, stages, smooth)? } else { bent(&outline, stages, smooth, seen) };
        made.ok_or(Refusal::WideDrawing)
    }

    /// 行列 `matrix` の後の、塗る先の格子に置いた多角形。`smooth` なら滑らかに塗り、`seen` は塗る先の画素の幅と高さ。
    ///
    /// # 契約
    /// - 拒む: 曲線の点か、切る計算があふれるほど遠い線は `WideDrawing`
    /// - 後: 塗る輪郭ごとの多角形。直線だけなら掛け合わせた行列で一度に移し、曲線があれば変換を一つずつ掛ける。有限でない点があれば空 @test(sake::guests d2dgeom::the_default_host_matches_windows)
    pub fn polygons(&self, matrix: Matrix, smooth: bool, seen: [u32; 2]) -> Result<Vec<Vec<Mark>>, Refusal> {
        let mut made = Vec::new();
        for (outline, stages) in &self.parts {
            let placed = if outline.curved() { bent(outline, (stages, matrix), smooth, seen) } else { straight(outline, (stages, matrix), smooth)? };
            let Some(placed) = placed else { return Ok(Vec::new()) };
            made.extend(placed);
        }
        Ok(made)
    }
}

/// 同じ点か (0 は符号によらない)。
///
/// # 契約
/// - 後: 横も縦も同じ値なら `true` @kani(d2d_ordered_rectangles)
#[must_use]
pub const fn same([x, y]: Point, [across, down]: Point) -> bool {
    x.equals(across) && y.equals(down)
}

/// 点の並びが全て有限か。
///
/// # 契約
/// - 後: 無限大も NaN も無ければ `true` @kani(d2d_ordered_rectangles)
pub(super) fn finite(points: &[Point]) -> bool {
    points.iter().flatten().all(|at| at.is_finite())
}

/// 点の並びのどれかが、原点から `most` より遠いか。
///
/// # 契約
/// - 後: 横か縦の大きさが `most` より大きい点があれば `true` @kani(d2d_ordered_rectangles)
pub(super) fn beyond(points: &[Point], most: Real) -> bool {
    points.iter().flatten().any(|at| most.below(at.abs()))
}

/// 塗る先の格子の多角形。有限でない点があれば `None`。
type Laid = Option<Vec<Vec<Mark>>>;

/// 直線だけの輪郭 `outline` を、変換 (内側から順の行列と、最後の行列) の後の格子に置く。
///
/// # 契約
/// - 拒む: [`guarded`] の断る線は `WideDrawing`
/// - 後: 滑らかなら掛け合わせた行列の点。画素ごとなら、図形の変換の後で、移動から半画素引いた最後の行列の点。遠い輪郭は [`GUARD`] で切る @test(sake::guests d2dgeom::the_default_host_matches_windows)
fn straight(outline: &Outline, (stages, last): (&[Matrix], Matrix), smooth: bool) -> Result<Laid, Refusal> {
    let own = stages.iter().copied().reduce(product);
    let whole = own.map(|own| product(own, last)).absent(Absent::Omitted, last);
    let shapes: Vec<Vec<Point>> = outline.filled().into_iter().map(|contour| {
        core::iter::once(contour.start).chain(contour.pieces.iter().map(Piece::last)).collect()
    }).collect();
    let through = |points: &[Point], matrix: Matrix| -> Vec<Point> { points.iter().map(|point| moved(matrix, *point)).collect() };
    let placed: Vec<Vec<Point>> = shapes.iter().map(|points| through(points, whole)).collect();
    if !placed.iter().all(|points| finite(points)) {
        return Ok(None);
    }
    let marks = |points: Vec<Point>, grid: Grid| -> Vec<Mark> { points.into_iter().map(|point| grid.mark(point)).collect() };
    if placed.iter().any(|points| beyond(points, REACH)) {
        let cut = placed.iter().map(|points| {
            Ok(marks(guarded(&guarded(points, true)?, false)?, if smooth { Grid::SmoothCut } else { Grid::Whole }))
        });
        return cut.collect::<Result<_, _>>().map(Some);
    }
    if smooth {
        return Ok(Some(placed.into_iter().map(|points| marks(points, Grid::Smooth)).collect()));
    }
    let own: Vec<Vec<Point>> = shapes.into_iter().map(|points| own.map(|own| through(&points, own)).absent_with(Absent::Omitted, || points.clone())).collect();
    let far = placed.iter().any(|points| beyond(points, GUARD));
    let [xx, xy, yx, yy, x, y] = last;
    let (last, grid) = if far { (last, Grid::Whole) } else { ([xx, xy, yx, yy, x - Real::HALF, y - Real::HALF], Grid::Shifted) };
    Ok(Some(own.iter().map(|points| marks(through(points, last), grid)).collect()))
}

/// 塗る先の画素の座標の輪郭 `outline` を、曲線を先に線に分けてから [`GUARD`] で切り、決まり `grid` の格子に置いた多角形。
///
/// # 契約
/// - 拒む: [`guarded`] の断る線は `WideDrawing`
/// - 後: 塗る輪郭ごとの、縦、横の順に切った多角形 @test(sake::guests d2dedge::the_default_host_matches_windows)
fn fenced(outline: &Outline, grid: Grid) -> Result<Vec<Vec<Mark>>, Refusal> {
    outline.filled().into_iter().map(|contour| {
        Ok(guarded(&guarded(&polygon(contour), true)?, false)?.into_iter().map(|point| grid.mark(point)).collect())
    }).collect()
}

/// 曲線のある輪郭 `outline` を、変換 (内側から順の行列と、最後の行列) の後の格子に置く。
///
/// # 契約
/// - 拒む: 有限でない点か、切れない遠い輪郭があれば `None`
/// - 後: 変換を一つずつ掛けた点を格子に置き、曲線を [`flattened`] の線に分けた多角形。[`REACH`] より遠い輪郭は先に [`held`] で切り、切れなければ `None` @test(sake::guests d2dgeom::the_default_host_matches_windows)
fn bent(outline: &Outline, (stages, last): (&[Matrix], Matrix), smooth: bool, seen: [u32; 2]) -> Laid {
    let mut placed = outline.clone();
    for matrix in stages.iter().chain(core::iter::once(&last)) {
        placed = placed.through(*matrix);
    }
    let points = placed.points();
    if !finite(&points) {
        return None;
    }
    let wide = beyond(&points, REACH);
    let cut = if smooth { Grid::SmoothCut } else { Grid::Whole };
    if wide && diagonal(&points, REACH) {
        return fenced(&placed, cut).ok();
    }
    if wide {
        placed.contours = held(placed.contours, REACH);
        if beyond(&placed.points(), REACH + REACH) {
            return None;
        }
    }
    let grid = if smooth && !wide { Grid::Smooth } else { cut };
    let edge = if smooth { 8 } else { 0 };
    let [right, bottom] = seen.map(|side| side.min(i32::MAX.cast_unsigned()).cast_signed().saturating_mul(16).saturating_add(edge));
    let polygons = placed.filled().into_iter().map(|contour| {
        let mut at = grid.mark(contour.start);
        let mut points = vec![at];
        for piece in &contour.pieces {
            match piece {
                Piece::Line(to) => points.push(grid.mark(*to)),
                Piece::Curve([first, second, to]) => points.extend(flattened([at, grid.mark(*first), grid.mark(*second), grid.mark(*to)], [edge, edge, right, bottom])),
            }
            at = points.last().copied().absent(Absent::Empty, at);
        }
        points
    });
    Some(polygons.collect())
}
