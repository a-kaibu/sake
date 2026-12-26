//! 28.4 固定小数点の多角形の走査。

use std::ops::Range;

use sake_num::{Absent, Clamped, OrAbsent as _};

use sake_geom::bands::joined;
use super::Rows;
use crate::division::{ceil_div, floor_div};

/// 28.4 の多角形の水平でない辺。
fn edges<P: AsRef<[(i64, i64)]>>(polys: &[P]) -> Vec<((i128, i128), (i128, i128))> {
    let mut edges = Vec::new();
    for p in polys.iter().map(AsRef::as_ref).filter(|p| p.len() >= 2) {
        let mut push = |a: (i64, i64), b: (i64, i64)| {
            if a.1 != b.1 {
                edges.push(((i128::from(a.0), i128::from(a.1)), (i128::from(b.0), i128::from(b.1))));
            }
        };
        for pair in p.windows(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            push(a, b);
        }
        let (Some(&first), Some(&last)) = (p.first(), p.last()) else { continue };
        push(last, first);
    }
    edges
}

/// 28.4 の頂点の多角形を、画素の上端の走査線で塗る行ごとの区間にする。
#[must_use]
pub fn polygon_rows<P: AsRef<[(i64, i64)]>>(polys: &[P], winding: bool, rows_to_draw: Range<i64>) -> Rows {
    let edges = edges(polys);
    let Some(lo) = edges.iter().map(|e| e.0.1.min(e.1.1)).min() else { return Vec::new() };
    let hi = edges.iter().map(|e| e.0.1.max(e.1.1)).max().absent(Absent::Empty, lo);
    let first = floor_div(lo, 16).max(i128::from(rows_to_draw.start));
    let end = floor_div(hi, 16).saturating_add(2).min(i128::from(rows_to_draw.end));
    let mut rows = Vec::new();
    for y128 in first..end {
        let yc = y128.saturating_mul(16);
        let mut xs: Vec<(i128, i128)> = Vec::new();
        for &((x0, y0), (x1, y1)) in &edges {
            if (y0 <= yc && yc < y1) || (y1 <= yc && yc < y0) {
                let den0 = y1.saturating_sub(y0);
                let num = x0.saturating_mul(den0).saturating_add(x1.saturating_sub(x0).saturating_mul(yc.saturating_sub(y0)));
                let (num, den) = if den0 < 0 { (num.saturating_neg(), den0.saturating_neg()) } else { (num, den0) };
                xs.push((ceil_div(num, den.saturating_mul(16)), if y1 > y0 { 1 } else { -1 }));
            }
        }
        xs.sort_unstable();
        let mut spans: Vec<(i64, i64)> = Vec::new();
        let mut push = |a: i128, b: i128| spans.push((i64::clamped(a), i64::clamped(b)));
        if winding {
            let mut depth = 0i128;
            let mut from = 0i128;
            for &(x, direction) in &xs {
                if depth == 0 {
                    from = x;
                }
                depth = depth.saturating_add(direction);
                if depth == 0 {
                    push(from, x);
                }
            }
        } else {
            let (pairs, _) = xs.as_chunks::<2>();
            for &[a, b] in pairs {
                push(a.0, b.0);
            }
        }
        let spans = joined(spans);
        if !spans.is_empty() {
            rows.push((i64::clamped(y128), spans));
        }
    }
    rows
}

/// 行の区間 `rows` のうち、`hole` の区間に入らない所。
///
/// # 契約
/// - 後: `rows` にあって `hole` に無い画素だけが残る @test(holes_are_cut_out)
#[must_use]
pub fn outside(rows: &Rows, hole: &Rows) -> Rows {
    rows.iter()
        .map(|(y, spans)| {
            let cuts = hole.binary_search_by_key(y, |(row, _)| *row).ok().and_then(|at| hole.get(at)).map(|(_, cuts)| cuts.as_slice()).absent(Absent::PastEnd, &[]);
            let mut left = Vec::new();
            for &(from, to) in spans {
                let mut at = from;
                for &(start, end) in cuts {
                    if start.min(to) > at {
                        left.push((at, start.min(to)));
                    }
                    at = at.max(end);
                }
                if to > at {
                    left.push((at, to));
                }
            }
            (*y, left)
        })
        .filter(|(_, left)| !left.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::outside;

    #[test]
    fn holes_are_cut_out() {
        let rows = vec![(3, vec![(0, 10), (12, 20)]), (4, vec![(5, 6)])];
        let hole = vec![(3, vec![(-4, 1), (3, 5), (9, 13), (19, 30)]), (5, vec![(0, 9)])];
        assert_eq!(outside(&rows, &hole), vec![(3, vec![(1, 3), (5, 9), (13, 19)]), (4, vec![(5, 6)])]);
        assert_eq!(outside(&rows, &rows), Vec::new());
    }
}
