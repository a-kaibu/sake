//! ドライバーの、傾いた細い線の画素 (guest/gl2slant.golden、Windows の互換パック)。
//!
//! Direct3D の向き (下が大きい) で数える。画素の菱形は中心から縦と横の長さの和が半画素より小さい所。
//! 終わりの端が菱形の外なら、線分が菱形に入る画素が点く。中なら、長い向きの中心の線 (横長の線は中心の行、
//! 縦長の線は中心の列) を、始点より先で、中心より手前の菱形の中で横切る画素が点く。
//!
//! 長い向きの一画素ごとに点くのは中心の位置の画素一つなので、求めるのは初めと最後の列 (縦長は行) だけ。
//! 端が菱形の辺の上にある線と、菱形の頂点をちょうど通る線は、この決まりでは決まらないので扱わない。

use super::{Stroke, Width};
use crate::shape::grid::{Spot, Sub};

/// 画素の中心から菱形の端まで (1/256 画素)。
const REACH: i128 = 128;

/// 長い向きと短い向きに並べた、始点と進み。Direct3D の向き。
#[derive(Clone, Copy)]
struct Course {
    /// 始点の長い向きの座標。
    from: i128,
    /// 始点の短い向きの座標。
    side: i128,
    /// 長い向きの進み (0 でない)。
    along: i128,
    /// 短い向きの進み (0 でない)。
    drift: i128,
}

impl Course {
    /// 長い向きの画素 `at` の中心を通る所の、短い向きの画素。
    fn row(self, at: i128) -> i128 {
        let center = at.saturating_mul(256).saturating_add(REACH);
        let value = self.side.saturating_mul(self.along).saturating_add(center.saturating_sub(self.from).saturating_mul(self.drift));
        value.saturating_mul(self.along.signum()).div_euclid(self.along.saturating_abs().saturating_mul(256))
    }

    /// 長い向きの画素 `at` が点くか。
    fn lit(self, at: i128) -> bool {
        let center = |cell: i128| cell.saturating_mul(256).saturating_add(REACH);
        let (long, short) = (center(at), center(self.row(at)));
        // 始点を中心から測る。
        let (x, y) = (self.from.saturating_sub(long), self.side.saturating_sub(short));
        let (end_x, end_y) = (x.saturating_add(self.along), y.saturating_add(self.drift));
        // 短い向きの中心を横切る所の、中心からの長い向きの位置に `drift` を掛けたもの。
        let crossing = x.saturating_mul(self.drift).saturating_sub(y.saturating_mul(self.along));
        if end_x.saturating_abs().saturating_add(end_y.saturating_abs()) < REACH {
            let behind = crossing.saturating_mul(self.drift.signum()).saturating_mul(self.along.signum());
            let started = y.saturating_mul(self.drift) <= 0;
            return behind < 0 && behind > REACH.saturating_mul(self.drift.saturating_abs()).saturating_neg() && started;
        }
        // 縦と横の長さの和は線の上で下に凸で折れるのは長い向きか短い向きが中心の所だけなので、始点かその二つが中なら入る。
        let passes = |at: i128, by: i128| at.min(at.saturating_add(by)) <= 0 && at.max(at.saturating_add(by)) >= 0;
        let within = |by: i128| crossing.saturating_abs() < REACH.saturating_mul(by.saturating_abs());
        x.saturating_abs().saturating_add(y.saturating_abs()) < REACH || (passes(x, self.along) && within(self.along)) || (passes(y, self.drift) && within(self.drift))
    }
}

/// 点 (`x`, `y`) が、どれかの画素の菱形の辺の上か。
fn on_edge(x: i128, y: i128) -> bool {
    let from = |at: i128| at.rem_euclid(256).saturating_sub(REACH).saturating_abs();
    from(x).saturating_add(from(y)) == REACH
}

/// 点 `from` から `to` の線 (端の画素の分だけ先まで) が、菱形の頂点をちょうど通るか。
fn through_vertex([x, y]: [i128; 2], [dx, dy]: [i128; 2]) -> bool {
    // 頂点はどれも、横の位置が半画素の倍数。
    let low = x.min(x.saturating_add(dx)).div_euclid(REACH).saturating_sub(2);
    let high = x.max(x.saturating_add(dx)).div_euclid(REACH).saturating_add(3);
    (low..=high).any(|step| {
        let at = step.saturating_mul(REACH);
        let reached = at.saturating_sub(x).saturating_mul(dy);
        if reached.rem_euclid(dx) != 0 {
            return false;
        }
        let height = y.saturating_add(reached.div_euclid(dx));
        let phase = (at.rem_euclid(256), height.rem_euclid(256));
        phase == (0, REACH) || phase == (REACH, 0)
    })
}

impl Stroke {
    /// 点 `from` から `to` への傾いた太さ 1 の線。`flipped` は面の行が Direct3D と逆向きか。
    ///
    /// # 契約
    /// - 拒む: 縦か横の線、端が菱形の辺の上の線、菱形の頂点を通る線は `None`
    /// - 後: 終わりの端が外の菱形に線分が入る画素と、中なら手前で中心の線を横切る画素 @test(slanted_lines_leave_their_diamonds)
    #[must_use]
    pub fn slanted(from: Spot, to: Spot, flipped: bool) -> Option<Stroke> {
        let turn = |at: Sub| if flipped { i128::from(at.0).saturating_neg() } else { i128::from(at.0) };
        let (x0, y0, x1, y1) = (i128::from(from.x.0), turn(from.y), i128::from(to.x.0), turn(to.y));
        let (dx, dy) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        if dx == 0 || dy == 0 || on_edge(x0, y0) || on_edge(x1, y1) || through_vertex([x0, y0], [dx, dy]) {
            return None;
        }
        let upright = dy.saturating_abs() > dx.saturating_abs();
        let course = if upright { Course { from: y0, side: x0, along: dy, drift: dx } } else { Course { from: x0, side: y0, along: dx, drift: dy } };
        let step = course.along.signum();
        let first = course.from.div_euclid(256).saturating_sub(step);
        let last = course.from.saturating_add(course.along).div_euclid(256).saturating_add(step);
        let count = last.saturating_sub(first).saturating_mul(step).saturating_add(1).max(0);
        let columns = |from: i128, by: i128| (0..count).map(move |at| from.saturating_add(at.saturating_mul(by)));
        let begun = columns(first, step).find(|&at| course.lit(at));
        let ended = columns(last, step.saturating_neg()).find(|&at| course.lit(at));
        // Direct3D の行を、下から数える行に戻す。
        let back = |at: i128| if upright && flipped { at.saturating_neg().saturating_sub(1) } else { at };
        let (ends, side, drift) = if upright { ([from.y, to.y], from.x, to.x.past(from.x)) } else { ([from.x, to.x], from.y, to.y.past(from.y)) };
        let [began, finished] = ends;
        let gone = finished.past(began);
        let (step, length) = (gone.signum(), gone.saturating_abs());
        let narrowed = |at: i128| i64::try_from(at).ok();
        let (start, stop) = match (begun, ended) {
            (Some(begun), Some(ended)) => (narrowed(back(begun))?, narrowed(back(ended))?.saturating_add(step)),
            // 点く画素が無い。
            (Some(_) | None, Some(_) | None) => {
                let start = narrowed(back(first))?;
                (start, start)
            }
        };
        let travelled = Sub::center(start).past(began).saturating_mul(step);
        let across = side.0.saturating_mul(length).saturating_add(travelled.saturating_mul(drift));
        Some(Stroke { upright, ends, step, from: start, to: stop, length, drift, across, width: Width::Pixels(1) })
    }
}
