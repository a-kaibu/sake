//! 角の継ぎ目と、点だけの図形の形。

use crate::figure::Contour;
use crate::pen::{Cap, HALF, Pen, TINY, Way};
use crate::real::Double;
use super::{Join, Rails};

/// 角で、縁の外側と内側に足す点。
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    /// 入る線と出る線の向き。
    pub(super) ways: [Way; 2],
    /// 向きの外積。
    pub(super) turn: Double,
    /// 出る線の、ペンの上の向き。
    pub(super) aim: Way,
    /// 角の外側の縁の、今の点と次の線の始めの点。
    pub(super) outer: [Way; 2],
}

impl Corner {
    /// 尖らせるか落とす角の、外側の縁の点。`held` は入る線の、ペンの上の向き。
    ///
    /// # 契約
    /// - 後: 限りに入る尖った角の点か、限りで切った二つの点か無しと、次の線の始めの点 @test(sake::guests d2dstroke::the_default_host_matches_windows)
    pub(super) fn sharp(&self, pen: &Pen, held: Way, join: Join) -> Vec<Way> {
        let Corner { ways: [from, to], turn, aim, outer: [at, next] } = *self;
        let limit = match join {
            Join::Miter(limit) | Join::MiterOrBevel(limit) => limit.larger(Double::ONE),
            Join::Bevel | Join::Round => return vec![next],
        };
        let zero = Double::ZERO;
        let (away, square) = (-aim.along(held), pen.radius * pen.radius);
        let gap = next - at;
        let (before, after) = (gap.across(to), gap.across(from));
        let crosses = if turn.below(zero) {
            before.below(zero) && zero.below(after) && turn.below(before * TINY)
        } else {
            zero.below(before) && after.below(zero) && (before * TINY).below(turn)
        };
        let tip = if crosses {
            let most = (square * limit) * limit;
            let fits = (most * away).at_most((most - (square + square)) * square);
            fits.then(|| at + from.times(before / turn))
        } else {
            away.below(zero).then_some(next)
        };
        let clipped = matches!(join, Join::Miter(_));
        let mut points: Vec<Way> = tip.into_iter().collect();
        let low = (square + away) * HALF;
        if tip.is_none() && clipped && zero.below(low) {
            let high = (square - away) * HALF;
            let high = if high.below(zero) { zero } else { high.root() };
            let (low, past) = (low.root(), (limit * pen.radius - high).larger(zero));
            if (past * TINY).below(low) {
                let past = past / low;
                points.extend([at + pen.ahead(held).times(past), next - pen.ahead(aim).times(past)]);
            }
        }
        // 限りの無い尖りを切ると、次の線の始めの点へは戻らない。
        if !clipped || limit.is_finite() || tip.is_some() {
            points.push(next);
        }
        points
    }
}

/// 動かない点 `at` に、向き `tangent` で始めと終わりの端の形 `caps` だけを描く輪郭。
///
/// # 契約
/// - 後: 二つの端をつないだ輪郭 @test(sake::guests d2dstroke::the_default_host_matches_windows)
#[must_use]
pub fn spot(pen: &Pen, at: Way, tangent: Way, [start, finish]: [Cap; 2]) -> Contour {
    let rails = Rails::new(pen, at, pen.aim(tangent));
    let (ahead, [right, left]) = (pen.ahead(rails.aim), rails.starts());
    let mut lines = start.lines(at, [right, left], -ahead);
    lines.extend(finish.lines(at, [left, right], ahead));
    rails.contour(&lines, &[])
}
