//! 整数の頂点の多角形の走査。辺の x は、交点を毎行求めるのではなく、X11 と同じ整数の増分で進む
//! (kikizake の GDI.RGN.POLYSCAN)。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use std::ops::Range;

use super::region::{Held, Region};
use sake_geom::bands::joined;
use super::{Rows, scan};
use crate::division::ceil_div;
use crate::geom::Rect;

/// 一つの辺。上端から下端へ一行ずつ進む。
struct Edge {
    /// 最後の行。
    last: i64,
    x: i64,
    m: i64,
    m1: i64,
    incr1: i64,
    incr2: i64,
    d: i64,
    /// 多角形の順で下へ向かうか。
    down: bool,
}

impl Edge {
    fn new(top: (i64, i64), bottom: (i64, i64), down: bool) -> Edge {
        let height = bottom.1.saturating_sub(top.1);
        let width = bottom.0.saturating_sub(top.0);
        let twice = |value: i64| value.saturating_mul(2);
        // Rust の `/` は C と同じく 0 へ切り捨てる。
        let m = width.checked_div(height).absent(Absent::DividedByZero, 0);
        let across = |by: i64| twice(height).saturating_mul(by);
        let (m1, incr1, incr2, d) = if width < 0 {
            let m1 = m.saturating_sub(1);
            let base = twice(width).saturating_neg();
            (m1, base.saturating_add(across(m1)), base.saturating_add(across(m)), base.saturating_add(across(m)).saturating_sub(twice(height)))
        } else {
            let m1 = m.saturating_add(1);
            let base = twice(width);
            (m1, base.saturating_sub(across(m1)), base.saturating_sub(across(m)), base.saturating_sub(across(m)))
        };
        Edge { last: bottom.1.saturating_sub(1), x: top.0, m, m1, incr1, incr2, d, down }
    }

    /// 次の行へ進める。
    const fn step(&mut self) {
        let over = if self.m1 > 0 { self.d > 0 } else { self.d >= 0 };
        let (by, change) = if over { (self.m1, self.incr1) } else { (self.m, self.incr2) };
        self.x = self.x.saturating_add(by);
        self.d = self.d.saturating_add(change);
    }
}

/// x の順に入れる。同じ x では後から来た辺を先にする。
fn insert(edges: &mut Vec<Edge>, edge: Edge) {
    let at = edges.iter().position(|other| other.x >= edge.x).absent(Absent::NotFound, edges.len());
    edges.insert(at, edge);
}

/// 辺の間の区間。偶奇なら順に二つずつ、`winding` なら向きの和が 0 でない間。
fn between(edges: &[Edge], winding: bool) -> Vec<(i64, i64)> {
    if !winding {
        return edges.as_chunks::<2>().0.iter().map(|[left, right]| (left.x, right.x)).collect();
    }
    let mut spans = Vec::new();
    let mut depth = 0i64;
    let mut start = 0;
    for edge in edges {
        if depth == 0 {
            start = edge.x;
        }
        depth = depth.saturating_add(if edge.down { 1 } else { -1 });
        if depth == 0 {
            spans.push((start, edge.x));
        }
    }
    spans
}

/// 多角形 `loops` の、`rows` の中の行ごとの区間。最後の頂点は最初の頂点へ繋がる。
///
/// # 契約
/// - 後: 行 y の区間は、y を上端以上下端未満に含む辺の x の間 @test(convex_rows_lie_between_the_exact_edges) @test(sake::guests gdipoly::the_default_host_matches_windows)
#[must_use]
pub fn rows<P: AsRef<[(i64, i64)]>>(loops: &[P], winding: bool, rows: Range<i64>) -> Rows {
    let mut entering: BTreeMap<i64, Vec<Edge>> = BTreeMap::new();
    for corners in loops.iter().map(AsRef::as_ref) {
        let before = corners.last().into_iter().chain(corners);
        for (&previous, &current) in before.zip(corners) {
            if previous.1 == current.1 {
                continue;
            }
            let (top, bottom, down) = if previous.1 > current.1 { (current, previous, false) } else { (previous, current, true) };
            insert(entering.entry(top.1).or_default(), Edge::new(top, bottom, down));
        }
    }
    let mut out = Rows::new();
    let mut active: Vec<Edge> = Vec::new();
    let mut y = i64::MIN;
    while y < rows.end {
        if active.is_empty() {
            let Some(next) = entering.keys().next().copied() else { break };
            y = next;
            if y >= rows.end {
                break;
            }
        }
        for edge in entering.remove(&y).into_iter().flatten() {
            insert(&mut active, edge);
        }
        if y >= rows.start {
            let spans = joined(between(&active, winding));
            if !spans.is_empty() {
                out.push((y, spans));
            }
        }
        active.retain_mut(|edge| {
            edge.step();
            edge.last != y
        });
        // 安定な整列: 同じ x の辺の順は変えない。
        active.sort_by_key(|edge| edge.x);
        y = y.saturating_add(1);
    }
    out
}

/// 軸に沿った四角形なら、その矩形。
fn rectangle(corners: &[(i64, i64)]) -> Option<Rect<i64>> {
    let (&[a, b, c, d], rest) = corners.split_first_chunk::<4>()?;
    let closed = rest.is_empty() || rest == [a];
    let across_first = a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0;
    let down_first = a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1;
    (closed && (across_first || down_first)).then(|| Rect { left: a.0.min(c.0), top: a.1.min(c.1), right: a.0.max(c.0), bottom: a.1.max(c.1) })
}

/// GDI が一つの単純な図形のための速い走査で領域にする多角形か: 一つで 40 点以下で、一周の間に上下の向きが一度ずつしか変わらない。
///
/// 他の図形の領域は、囲む矩形が図形の最も下の頂点まで届く (kikizake の GDI.RGN.LOOSE)。
fn simple<P: AsRef<[(i64, i64)]>>(loops: &[P]) -> bool {
    let [corners] = loops else { return false };
    let corners = corners.as_ref();
    let mut ways = Vec::new();
    let mut from = corners.last().copied();
    for &to in corners {
        if let Some(from) = from
            && from.1 != to.1
        {
            ways.push(to.1 > from.1);
        }
        from = Some(to);
    }
    let mut before = ways.last().copied();
    let mut turns = 0_usize;
    for way in ways {
        if before.is_some_and(|before| before != way) {
            turns = turns.saturating_add(1);
        }
        before = Some(way);
    }
    corners.len() <= 40 && turns <= 2
}

/// 図形 `loops` の走査の区間 `rows` の領域。`low` は図形の最も下の頂点の行。
///
/// # 契約
/// - 後: 点は `rows` の区間の点。囲む矩形の下端は、GDI の速い走査に当たらない図形なら `low` まで届く @test(only_general_figures_reach_their_lowest_corner)
#[must_use]
fn figure_region<P: AsRef<[(i64, i64)]>>(loops: &[P], rows: &Rows, low: i64) -> Held {
    let region = Region::of_rows(rows);
    if simple(loops) { region.into() } else { Held::reaching(region, low) }
}

/// 図形 `loops` の最も下の頂点の y。水平なだけの図形は数えない。
fn lowest<P: AsRef<[(i64, i64)]>>(loops: &[P]) -> i64 {
    let ends = |corners: &P| {
        let ys = || corners.as_ref().iter().map(|corner| corner.1);
        ys().min().zip(ys().max()).filter(|(top, bottom)| top < bottom).map(|(_, bottom)| bottom)
    };
    loops.iter().filter_map(ends).max().absent(Absent::Empty, 0)
}

/// CreatePolygonRgn の領域。
///
/// # 契約
/// - 後: 軸に沿った四角形はその矩形、他は [`rows`] の区間の領域 @test(only_general_figures_reach_their_lowest_corner)
#[must_use]
pub fn region(corners: &[(i32, i32)], winding: bool) -> Held {
    regions(&[corners], winding)
}

/// CreatePolyPolygonRgn の領域: 多角形 `loops` を一つの図形として塗る。
///
/// # 契約
/// - 後: 軸に沿った四角形一つならその矩形、他は [`rows`] の区間の領域 @test(only_general_figures_reach_their_lowest_corner) @test(sake::guests rgnpoly::the_default_host_matches_windows)
#[must_use]
pub fn regions<P: AsRef<[(i32, i32)]>>(loops: &[P], winding: bool) -> Held {
    let wide = |corners: &P| corners.as_ref().iter().map(|&(x, y)| (i64::from(x), i64::from(y))).collect();
    let loops: Vec<Vec<(i64, i64)>> = loops.iter().map(wide).collect();
    loops_region(&loops, winding)
}

/// 画素の点の図形 `loops` を合わせた領域。
///
/// # 契約
/// - 後: 軸に沿った四角形一つならその矩形、他は [`rows`] の区間の領域 @test(only_general_figures_reach_their_lowest_corner) @test(sake::guests pathfill::the_default_host_matches_windows)
#[must_use]
pub(super) fn loops_region<P: AsRef<[(i64, i64)]>>(loops: &[P], winding: bool) -> Held {
    if let [corners] = loops
        && let Some(area) = rectangle(corners.as_ref())
    {
        return Region::rect(area).into();
    }
    figure_region(loops, &rows(loops, winding, i64::MIN..i64::from(i32::MAX)), lowest(loops))
}

/// 28.4 の点の図形 `loops` を合わせた領域。
///
/// # 契約
/// - 後: [`scan::polygon_rows`] の区間の領域 @test(sake::guests pathfill::the_default_host_matches_windows)
#[must_use]
pub(super) fn fixed_region<P: AsRef<[(i64, i64)]>>(loops: &[P], winding: bool) -> Held {
    figure_region(loops, &scan::polygon_rows(loops, winding, i64::MIN..i64::from(i32::MAX)), ceil_div(lowest(loops), 16))
}

#[cfg(test)]
mod tests;
