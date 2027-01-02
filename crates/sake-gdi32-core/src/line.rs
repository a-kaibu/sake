//! 端点が 28.4 固定小数点の化粧線 (1 画素の実線) が灯す画素。

use sake_raster::division::{ceil_div, floor_div};
use sake_raster::gdi::figure::{Spot, whole};
use sake_raster::geom::Point;

use crate::surface::Area;

/// 28.4 固定小数点の線分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// 始点。
    pub from: (i64, i64),
    /// 終点 (線はここを含まない)。
    pub to: (i64, i64),
}

/// 引く順に数えた線の画素のうち、窓に入るもの。窓の外の画素は数だけを持つ (線の長さに比例した確保をしない。
/// DC の破線の位相は窓の外の画素でも進む)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// 窓の外も含む画素の数。
    pub count: u64,
    /// 窓に入る画素と、引く順の番号。番号の小さい順。
    pub seen: Vec<(u64, (i64, i64))>,
}

impl Drawn {
    /// 後ろに線 `next` を続ける。数が `u64` に収まらなければ `None`。
    fn then(mut self, next: Drawn) -> Option<Drawn> {
        for (index, spot) in next.seen {
            self.seen.push((self.count.checked_add(index)?, spot));
        }
        self.count = self.count.checked_add(next.count)?;
        Some(self)
    }

    /// 引く順に並んだ全ての画素 `spots` のうち、窓 `window` に入るもの。
    fn within(window: Area, spots: &[(i64, i64)]) -> Option<Drawn> {
        let mut drawn = Drawn::default();
        for &spot in spots {
            if holds(window, spot) {
                drawn.seen.push((drawn.count, spot));
            }
            drawn.count = drawn.count.checked_add(1)?;
        }
        Some(drawn)
    }
}

/// 窓が画素を含むか。
const fn holds(window: Area, (x, y): (i64, i64)) -> bool {
    window.left <= x && x < window.right && window.top <= y && y < window.bottom
}

/// 28.4 固定小数点の化粧線の画素。線が画素の菱形を横切るとき灯し、終点の菱形では灯さない。
/// 並びは始点から終点への向き。画素の番号が `i64` に収まらなければ `None`。
///
/// # 契約
/// - 後: 窓を限らない答えから窓の画素を選んだものと同じ数と番号 @test(a_window_keeps_the_numbers_of_the_whole_line)
#[must_use]
pub fn spots(Segment { from: a, to: b }: Segment, window: Area) -> Option<Drawn> {
    // 両端からこの数の段は、画素を全て数える。間の段は主な向きの一段に一つずつ灯る。
    const ENDS: i64 = 4;
    let course = Course::of(a, b);
    let start = if course.wide { a.0 } else { a.1 };
    let end = if course.wide { b.0 } else { b.1 };
    let low = i64::try_from(floor_div(i128::from(start.min(end)), 16)).ok()?.checked_sub(1)?;
    let high = i64::try_from(floor_div(i128::from(start.max(end)), 16)).ok()?.checked_add(2)?;
    if high.checked_sub(low)? < ENDS.checked_mul(2)? {
        return Drawn::within(window, &course.steps((low, high), None)?);
    }
    let (inner_low, inner_high) = (low.checked_add(ENDS)?, high.checked_sub(ENDS)?);
    let below = Drawn::within(window, &course.steps((low, inner_low.checked_sub(1)?), None)?)?;
    let above = Drawn::within(window, &course.steps((inner_high.checked_add(1)?, high), None)?)?;
    let inner = course.interior(window, (inner_low, inner_high))?;
    if start < end { below.then(inner)?.then(above) } else { above.then(inner)?.then(below) }
}

/// 一本の線と、その進み方。
#[derive(Clone, Copy, Debug)]
struct Course {
    from: (i64, i64),
    to: (i64, i64),
    /// 終点への向き。
    delta: (i128, i128),
    /// 主な向きが x (x の幅が y の幅以上)。
    wide: bool,
}

impl Course {
    fn of(from: (i64, i64), to: (i64, i64)) -> Course {
        let delta = (i128::from(to.0).saturating_sub(i128::from(from.0)), i128::from(to.1).saturating_sub(i128::from(from.1)));
        Course { from, to, delta, wide: delta.0.abs() >= delta.1.abs() }
    }

    /// 主な向きの段 `major` の画素を、引く順に。
    fn steps(self, major: (i64, i64), minor: Option<(i64, i64)>) -> Option<Vec<(i64, i64)>> {
        let mut found = crossed(self.from, self.to, Bounds::of(self.from, self.to, major, self.wide, minor)?)?;
        found.sort_by_key(|&(x, y)| i128::from(x).saturating_mul(self.delta.0).saturating_add(i128::from(y).saturating_mul(self.delta.1)));
        Some(found)
    }

    /// 両端から離れた段 `inner` の画素。一段に一つずつ灯るので、数は段の数で、番号は端からの段の番号。
    fn interior(self, window: Area, inner: (i64, i64)) -> Option<Drawn> {
        let forward = if self.wide { self.delta.0 > 0 } else { self.delta.1 > 0 };
        let from = inner.0.max(if self.wide { window.left } else { window.top });
        let to = inner.1.min(if self.wide { window.right } else { window.bottom }.saturating_sub(1));
        let minor_from = if self.wide { window.top } else { window.left };
        let minor_to = if self.wide { window.bottom } else { window.right }.saturating_sub(1);
        let count = u64::try_from(inner.1.checked_sub(inner.0)?).ok()?.checked_add(1)?;
        let mut seen = Vec::new();
        if from <= to && minor_from <= minor_to {
            for spot in self.steps((from, to), Some((minor_from, minor_to)))? {
                let step = if self.wide { spot.0 } else { spot.1 };
                let index = if forward { step.checked_sub(inner.0)? } else { inner.1.checked_sub(step)? };
                if holds(window, spot) {
                    seen.push((u64::try_from(index).ok()?, spot));
                }
            }
        }
        Some(Drawn { count, seen })
    }
}

/// 整数の画素の端点を結ぶ線の画素の並び (終点は含まない。実機で測った規則: 主な方向に 1 ずつ進め、従う方向は絶対の座標で
/// 真ん中ちょうどを下に丸める)。`from` と `to` は画素の座標。長さか画素が `i64` に収まらなければ `None`。
#[must_use]
pub fn cosmetic(Segment { from: (x0, y0), to: (x1, y1) }: Segment, window: Area) -> Option<Drawn> {
    let dx = x1.checked_sub(x0)?;
    let dy = y1.checked_sub(y0)?;
    let adx = dx.unsigned_abs();
    let ady = dy.unsigned_abs();
    let steps = i64::try_from(adx.max(ady)).ok()?;
    // 主な方向の座標が窓に入る番号 `first..end` だけを回す。
    let (start, delta, low, high) = if adx >= ady { (x0, dx, window.left, window.right) } else { (y0, dy, window.top, window.bottom) };
    let (first, end) = if delta >= 0 {
        (low.saturating_sub(start), high.saturating_sub(start))
    } else {
        (start.saturating_sub(high).saturating_add(1), start.saturating_sub(low).saturating_add(1))
    };
    // 主軸に 1 ずつ進め、従軸の座標は有理数のまま計算して絶対の座標で真ん中ちょうどを
    // 下に丸める (ceil(v − 1/2)。kikizake lines-32 の line-out・line-in の 289+289 本で一致)。
    // 終点は含まない。
    let mut seen = Vec::new();
    for i in first.clamp(0, steps)..end.clamp(0, steps) {
        // 主軸の始点 major・増分 d_major、従軸の始点 minor・増分 d_minor、主軸の長さ length の i 番目の (主, 従)。
        let step = |major: i64, d_major: i64, minor: i64, d_minor: i64| -> Option<(i64, i64)> {
            let along = major.checked_add(d_major.signum().checked_mul(i)?)?;
            let den = steps;
            let num = minor.checked_mul(den).and_then(|v| v.checked_add(d_minor.checked_mul(i)?))?;
            let across = ceil_div(num.checked_mul(2).and_then(|v| v.checked_sub(den))?, den.checked_mul(2)?);
            Some((along, across))
        };
        let spot = if adx >= ady {
            step(x0, dx, y0, dy)?
        } else {
            let (y, x) = step(y0, dy, x0, dx)?;
            (x, y)
        };
        if holds(window, spot) {
            seen.push((u64::try_from(i).ok()?, spot));
        }
    }
    Some(Drawn { count: u64::try_from(steps).ok()?, seen })
}

/// 28.4 の点を順に結ぶ線の画素を、引く順に数えたもののうち窓 `window` に入るもの。各線は終点を含まない。両端が画素の中心なら
/// [`cosmetic`]、他は [`spots`]。範囲を越えれば `None`。
#[must_use]
pub fn path(points: &[Spot], window: Area) -> Option<Drawn> {
    let pixel = |at: Spot| Some(Point { x: floor_div(at.0, 16), y: floor_div(at.1, 16) }).filter(|&pixel| whole(pixel) == at).map(|Point { x, y }| (x, y));
    let mut found = Drawn::default();
    for (&from, &to) in points.iter().zip(points.iter().skip(1)) {
        found = found.then(match (pixel(from), pixel(to)) {
            (Some(from), Some(to)) => cosmetic(Segment { from, to }, window)?,
            _ => spots(Segment { from, to }, window)?,
        })?;
    }
    Some(found)
}

/// 調べる画素の範囲 (両端を含む)。
#[derive(Clone, Copy, Debug)]
struct Bounds {
    x: (i64, i64),
    y: (i64, i64),
}

impl Bounds {
    /// 線 `a`・`b` の主な向き (`wide` なら x) の段 `major` の画素を全て含む範囲。`minor` があれば、従う向きをその中に限る。
    fn of(a: (i64, i64), b: (i64, i64), major: (i64, i64), wide: bool, minor: Option<(i64, i64)>) -> Option<Bounds> {
        let turned = |(x, y): (i64, i64)| if wide { (i128::from(x), i128::from(y)) } else { (i128::from(y), i128::from(x)) };
        let ((m0, n0), (m1, n1)) = (turned(a), turned(b));
        let (dm, dn) = (m1.saturating_sub(m0), n1.saturating_sub(n0));
        // 段の両隣の画素の中心で線が通る、従う向きの画素。端点の間に限る。
        let at = |step: i64| -> Option<i128> {
            if dm == 0 {
                return Some(floor_div(n0, 16));
            }
            let along = i128::from(step).saturating_mul(16).clamp(m0.min(m1), m0.max(m1));
            Some(floor_div(n0.saturating_add(floor_div(dn.saturating_mul(along.saturating_sub(m0)).saturating_mul(dm.signum()), dm.abs())), 16))
        };
        let (first, second) = (at(major.0.checked_sub(1)?)?, at(major.1.checked_add(1)?)?);
        let low = i64::try_from(first.min(second)).ok()?.checked_sub(2)?;
        let high = i64::try_from(first.max(second)).ok()?.checked_add(2)?;
        let across = match minor {
            Some((from, to)) => (low.max(from), high.min(to)),
            None => (low, high),
        };
        Some(if wide { Bounds { x: major, y: across } } else { Bounds { x: across, y: major } })
    }
}

/// 28.4 の線が灯す画素のうち範囲 `within` のものを、上の行から左の順に並べたもの。
fn crossed(a: (i64, i64), b: (i64, i64), within: Bounds) -> Option<Vec<(i64, i64)>> {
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
    let ((x0, x1), (y0, y1)) = ((x0.max(within.x.0), x1.min(within.x.1)), (y0.max(within.y.0), y1.min(within.y.1)));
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
