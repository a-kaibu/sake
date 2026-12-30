//! 走査線ごとの、輪郭と交わる所。

use super::*;

/// 一つの行か列の交わり: 灯り始める番号と、灯り終えた次の番号。
#[derive(Clone, Debug, Default)]
pub(super) struct Crossings {
    pub(super) on: Vec<i64>,
    pub(super) off: Vec<i64>,
}

/// 行か列の番号ごとの交わり。
#[derive(Clone, Debug, Default)]
pub(super) struct Lines {
    pub(super) found: BTreeMap<i64, Crossings>,
    /// 番号の (行か列, 交わり) ごとの交わりの位置。位置を覚える走査だけにある。
    pub(super) positions: Option<BTreeMap<(i64, i64), Vec<i64>>>,
}

impl Lines {
    /// 番号 `line` の行か列の、番号 `at` の交わりを足す。
    #[flux_rs::spec(fn(&mut Self, i64, i64, bool))]
    pub(super) fn cross(&mut self, line: i64, at: i64, on: bool) {
        let crossings = self.found.entry(line).or_default();
        if on { crossings.on.push(at) } else { crossings.off.push(at) }
    }

    /// 位置を覚える走査なら、番号 `line` の行か列の番号 `at` の交わりの位置を足す。
    fn place(&mut self, line: i64, at: i64, position: impl FnOnce() -> i64) {
        if let Some(positions) = &mut self.positions {
            positions.entry((line, at)).or_default().push(position());
        }
    }

    /// 単調な二次曲線 (点は (進む軸, 交わる軸) の組) が横切る真ん中ごとの交わりの位置。曲線の式を 2 分して求める。
    pub(super) fn curve_positions(&mut self, [from, control, to]: [(i64, i64); 3]) {
        if self.positions.is_none() {
            return;
        }
        const WHOLE: i128 = 1 << 30;
        let at = |t: i128, [p, q, r]: [i64; 3]| {
            let rest = WHOLE.saturating_sub(t);
            let sum = rest.saturating_mul(rest).saturating_mul(i128::from(p)).saturating_add(t.saturating_mul(rest).saturating_mul(2).saturating_mul(i128::from(q))).saturating_add(t.saturating_mul(t).saturating_mul(i128::from(r)));
            sum / (WHOLE * WHOLE)
        };
        let (low, high) = (from.0.min(to.0), from.0.max(to.0));
        let rising = to.0 > from.0;
        for line in floor_div(low.wrapping_add(32), 64)..floor_div(high.wrapping_sub(33), 64).wrapping_add(1) {
            let target = i128::from(center(line).0);
            let (mut before, mut after) = (0_i128, WHOLE);
            while before.saturating_add(1) < after {
                let middle = i128::midpoint(before, after);
                if (at(middle, [from.0, control.0, to.0]) < target) == rising {
                    before = middle;
                } else {
                    after = middle;
                }
            }
            let Ok(position) = i64::try_from(at(after, [from.1, control.1, to.1])) else { continue };
            let index = floor_div(position.wrapping_sub(32), 64);
            for crossing in [index, index.wrapping_add(1)] {
                self.place(line, crossing, || position);
            }
        }
    }

    /// 番号 `line` の行か列の番号 `at` の細い所で灯す標本: `at` の一つ前。位置を覚える走査で、二つの交わりの真ん中が二つの標本の
    /// 真ん中の間より上なら `at`。
    pub(super) fn nearer(&self, line: i64, at: i64) -> Option<i64> {
        let found = self.positions.as_ref()?.get(&(line, at))?;
        let (least, most) = (found.iter().min()?, found.iter().max()?);
        let above = found.len() >= 2 && least.saturating_add(*most) > at.saturating_mul(128);
        Some(if above { at } else { at.wrapping_sub(1) })
    }

    /// 番号 `line` の行か列の、番号 `at` の交わりの数。
    pub(super) fn count(&self, line: i64, at: i64) -> usize {
        self.found.get(&line).map(|crossings| crossings.on.iter().chain(&crossings.off).filter(|found| **found == at).count()).absent(Absent::NotFound, 0)
    }

    /// 直線の辺が横切る真ん中ごとの交わり (両端の真ん中は除く)。点は (進む軸, 交わる軸) の組。
    ///
    /// # 契約
    /// - 後: `on` なら交わりの位置以上、そうでなければ超える最初の真ん中の番号を、横切る番号ごとに足した @test(straight_edges_light_the_centers_on_both_sides)
    pub(super) fn edge(&mut self, from: At, to: At, on: bool) {
        let (low, high) = if to.0 > from.0 { (from, to) } else { (to, from) };
        let (width, height) = (high.1 - low.1, high.0 - low.0);
        for line in floor_div(low.0.0.wrapping_add(32), 64)..floor_div(high.0.0.wrapping_sub(33), 64).wrapping_add(1) {
            // 交わりの位置 - 32 の height 倍。
            let past = (low.1 - Wrapping(32)) * height + (center(line) - low.0) * width;
            let pitch = height * Wrapping(64);
            let at = if on { ceil_div(past.0, pitch.0) } else { floor_div(past.0, pitch.0).wrapping_add(1) };
            self.cross(line, at, on);
            self.place(line, at, || low.1.0.wrapping_add(floor_div(((center(line) - low.0) * width).0, height.0)));
        }
    }

    /// 並べた交わりの組。
    pub(super) fn pairs(&self) -> Option<Vec<(i64, Vec<Span>)>> {
        let pair = |(line, crossings): (&i64, &Crossings)| {
            let (mut on, mut off) = (crossings.on.clone(), crossings.off.clone());
            on.sort_unstable();
            off.sort_unstable();
            (on.len() == off.len()).then(|| (*line, on.into_iter().zip(off).collect()))
        };
        self.found.iter().map(pair).collect()
    }
}

/// 割る数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Over(pub i64);

/// `n / d` を近い整数に丸める (半分は 0 から遠い方)。
///
/// # 契約
/// - 前: `d` は 0 でない
/// - 後: `n / d` に最も近い整数 (半分は 0 から遠い方)。`d` が 0 なら 0 @kani(gdi_scan_nearest)
#[must_use]
pub const fn nearest(n: i64, Over(d): Over) -> i64 {
    let (Some(half), whole) = (d.unsigned_abs().checked_div(2), n.unsigned_abs()) else { return 0 };
    let Some(size) = whole.wrapping_add(half).checked_div(d.unsigned_abs()) else { return 0 };
    if (n < 0) == (d < 0) { size.cast_signed() } else { size.cast_signed().wrapping_neg() }
}

/// [`nearest`] の [`Units`] 版。
///
/// # 契約
/// - 前: `d` は 0 でない
/// - 後: `n / d` に最も近い整数 (半分は 0 から遠い方) @kani(gdi_scan_nearest)
pub(super) const fn over(n: Units, d: Units) -> Units {
    Wrapping(nearest(n.0, Over(d.0)))
}
