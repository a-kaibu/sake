//! 端点が 28.4 固定小数点の化粧線 (1 画素の実線) が灯す画素。

use sake_raster::division::floor_div;

/// 28.4 固定小数点の線分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 始点。
    pub from: (i64, i64),
    /// 終点 (線はここを含まない)。
    pub to: (i64, i64),
}

/// 28.4 固定小数点の化粧線の画素。線が画素の菱形を横切るとき灯し、終点の菱形では灯さない。
/// 並びは始点から終点への向き。画素の番号が `i64` に収まらなければ `None`。
#[must_use]
pub fn spots(Segment { from: a, to: b }: Segment) -> Option<Vec<(i64, i64)>> {
    let mut spots = crossed(a, b)?;
    let (dx, dy) = (i128::from(b.0).saturating_sub(i128::from(a.0)), i128::from(b.1).saturating_sub(i128::from(a.1)));
    spots.sort_by_key(|&(x, y)| i128::from(x).saturating_mul(dx).saturating_add(i128::from(y).saturating_mul(dy)));
    Some(spots)
}

/// 28.4 の線が灯す画素を、上の行から左の順に並べたもの。
fn crossed(a: (i64, i64), b: (i64, i64)) -> Option<Vec<(i64, i64)>> {
    let (ax, ay, bx, by) = (i128::from(a.0), i128::from(a.1), i128::from(b.0), i128::from(b.1));
    let (dx, dy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    if dx == 0 && dy == 0 {
        return Some(Vec::new());
    }
    let px = |v: i128| floor_div(v, 16);
    // 端点の間の画素に前後の余白 (1 と 2) をつけた範囲。
    let span = |a: i128, b: i128| -> Option<(i64, i64)> {
        let low = px(a.min(b)).checked_sub(1)?;
        let high = px(a.max(b)).checked_add(2)?;
        match (i64::try_from(low), i64::try_from(high)) {
            (Ok(low), Ok(high)) => Some((low, high)),
            _ => None,
        }
    };
    let ((x0, x1), (y0, y1)) = (span(ax, bx)?, span(ay, by)?);
    if dx.abs() == dy.abs() && (if dx == dy { ax.saturating_sub(ay) } else { ax.saturating_add(ay) }).rem_euclid(16) == 8 {
        let (lo, hi) = (ax.min(bx), ax.max(bx));
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (cx, cy) = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
                let (ex0, ex1) = if dx == dy { (cx.saturating_sub(8), cx) } else { (cx, cx.saturating_add(8)) };
                let edge_x = if dx == dy { cx.saturating_sub(8) } else { cx.saturating_add(8) };
                let on_line = dx.saturating_mul(cy.saturating_sub(ay)) == dy.saturating_mul(edge_x.saturating_sub(ax));
                if on_line && lo.max(ex0) <= hi.min(ex1) && !(ex0..=ex1).contains(&bx) {
                    out.push((x, y));
                }
            }
        }
        return Some(out);
    }
    let on = |x: i128, y: i128| {
        let (ux, uy) = (x.saturating_sub(ax), y.saturating_sub(ay));
        dx.saturating_mul(uy).saturating_sub(dy.saturating_mul(ux)) == 0 && (0..=dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))).contains(&ux.saturating_mul(dx).saturating_add(uy.saturating_mul(dy)))
    };
    let inside = |p: (i128, i128), c: (i128, i128)| p.0.saturating_sub(c.0).abs().saturating_add(p.1.saturating_sub(c.1).abs()) < 8 || p == (c.0.saturating_add(8), c.1) || p == (c.0, c.1.saturating_add(8));
    let crosses = |c: (i128, i128)| {
        let (ox, oy) = (ax.saturating_sub(c.0), ay.saturating_sub(c.1));
        let mut ts: Vec<(i128, i128)> = vec![(0, 1), (1, 1)];
        if dx != 0 {
            ts.push(if dx > 0 { (ox.saturating_neg(), dx) } else { (ox, dx.saturating_neg()) });
        }
        if dy != 0 {
            ts.push(if dy > 0 { (oy.saturating_neg(), dy) } else { (oy, dy.saturating_neg()) });
        }
        ts.iter().any(|&(n, d)| (0..=d).contains(&n) && (ox.saturating_mul(d).saturating_add(n.saturating_mul(dx))).abs().saturating_add((oy.saturating_mul(d).saturating_add(n.saturating_mul(dy))).abs()) < d.saturating_mul(8)) || on(c.0.saturating_add(8), c.1) || on(c.0, c.1.saturating_add(8))
    };
    let end = (bx, by);
    let column = |at: i128| i64::try_from(px(at)).ok();
    let mut out = Vec::new();
    for y in y0..=y1 {
        // この行の画素の菱形に届く y の間で、線の通る x の両端。
        let reach = |edge: i128| if dy == 0 { None } else { Some(ax.saturating_add(floor_div(dx.saturating_mul(edge.saturating_sub(ay)).saturating_mul(dy.signum()), dy.abs()))) };
        let middle = i128::from(y).saturating_mul(16);
        let (from, to) = match (reach(middle.saturating_sub(8)), reach(middle.saturating_add(8))) {
            (Some(above), Some(below)) => (column(above.min(below))?.saturating_sub(1).max(x0), column(above.max(below))?.saturating_add(2).min(x1)),
            _ => (x0, x1),
        };
        for x in from..=to {
            let c = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
            if crosses(c) && !inside(end, c) {
                out.push((x, y));
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
