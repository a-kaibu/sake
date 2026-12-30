//! 輪郭の向きの変わる所。

use super::*;

impl Scan {
    /// 続く二つの制御点の間の曲線の上の点。
    pub(super) fn middle(&self, p: At, q: At) -> At {
        let up = match self.midpoint {
            Midpoint::Upward => Wrapping(1),
            Midpoint::Downward => Wrapping(0),
        };
        ((p.0 + q.0 + up) >> 1, (p.1 + q.1 + up) >> 1)
    }

    /// 頂点 `next` へ進む: 今の頂点が行の真ん中に乗っていれば、前後の向きから交わりを足す。
    pub(super) fn vertex(&mut self, vertices: &mut Vertices, next: At) {
        if next == vertices.now {
            return;
        }
        if vertices.second.is_none() {
            vertices.second = Some(next);
        }
        if let Some(before) = vertices.before {
            self.turn(before, vertices.now, next);
        }
        vertices.before = Some(vertices.now);
        vertices.now = next;
    }

    /// 頂点 `at` (前は `before`、次は `after`) の行と列の交わり。
    pub(super) fn turn(&mut self, before: At, at: At, after: At) {
        let toward = |from: At, to: At| ((to.0 - from.0).0.signum(), (to.1 - from.1).0.signum());
        let (arrive, leave) = (toward(before, at), toward(at, after));
        let add = |lines: &mut Lines, line: Units, across: Units, starts: bool, ends: bool| {
            if starts {
                lines.cross(floor_div(line.0, 64), floor_div(across.0.wrapping_add(31), 64), true);
            }
            if ends {
                lines.cross(floor_div(line.0, 64), floor_div(across.0.wrapping_add(32), 64), false);
            }
        };
        if at.1.0.rem_euclid(64) == 32 {
            let (starts, ends) = corner(Bend { before: arrive, after: leave });
            add(&mut self.rows, at.1, at.0, starts, ends);
        }
        if at.0.0.rem_euclid(64) == 32 {
            let sideways = |(x, y): (i64, i64)| (y.wrapping_neg(), x);
            let (ends, starts) = corner(Bend { before: sideways(arrive), after: sideways(leave) });
            add(&mut self.columns, at.0, at.1, starts, ends);
        }
    }
}

/// 行ごとの、標本の真ん中を含む灯りの範囲 (補う前)。
///
/// # 契約
/// - 前: `pairs` は行の交わりの組
/// - 後: 並べた灯り始めと灯り終えを順に組にした、空でない範囲。逆の組 (輪郭が裏返しに重なる所) も、二つの番号の間を灯す @test(straight_edges_light_the_centers_on_both_sides) @test(a_reversed_overlap_is_lit)
pub(super) fn bare(pairs: &[(i64, Vec<Span>)]) -> BTreeMap<i64, Vec<Span>> {
    let mut lit = BTreeMap::new();
    for (row, spans) in pairs {
        let mut kept: Vec<Span> = Vec::new();
        for &(start, end) in spans {
            if start != end {
                kept.push((start.min(end), start.max(end)));
            }
        }
        lit.insert(*row, kept);
    }
    lit
}

/// 二つの差の符号が反対か (どちらも 0 でない)。
pub(super) const fn opposite(p: Units, q: Units) -> bool {
    p.0.signum().wrapping_mul(q.0.signum()) < 0
}

/// 曲線を、向きの変わる軸 (主の軸) の極値で分ける位置。引数は (主の軸, もう一つの軸) の組で、`before` は始点から制御点、`after` は制御点から
/// 終点への差。
///
/// # 契約
/// - 前: `before` と `after` の主の軸の符号は反対
/// - 後: (主の軸の極値, 前の片の制御点, 分ける点, 後ろの片の制御点)。主の軸の他は [`nearest`] で丸めた値 @test(curves_stay_near_the_exact_parabola)
pub(super) fn extremum(from: At, control: At, before: (Units, Units), after: (Units, Units)) -> (Units, Units, Units, Units) {
    let whole = before.0 - after.0;
    let left = from.1 + over(before.1 * before.0, whole);
    let right = control.1 + over(after.1 * before.0, whole);
    let at = left + over((right - left) * before.0, whole);
    (from.0 + over(before.0 * before.0, whole), left, at, right)
}
