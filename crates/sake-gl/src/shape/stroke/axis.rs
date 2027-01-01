//! ドライバーの、縦か横の細い線の画素 (guest/gl2ends.golden、Windows の互換パック)。
//!
//! Direct3D の菱形を出る決まりそのもの。菱形は画素の中心から縦と横の長さの和が半画素までで、
//! Direct3D の向き (下と右が大きい) で下の二辺と下の頂点を含み、縦長の線では右の頂点も含む。
//! 線分が菱形に入り、終わりの端が菱形の中に無い画素が点く。

use super::{Stroke, Width};
use crate::number::whole;
use crate::shape::grid::{Spot, Sub};

/// 線に沿った向きで、一つの画素の菱形が線と重なる区間。
#[derive(Clone, Copy)]
struct Chord {
    /// 中心からの半分の長さ (1/256 画素)。
    half: i64,
    /// 座標の小さい端を含むか。
    low: bool,
    /// 座標の大きい端を含むか。
    high: bool,
}

impl Chord {
    /// 端の点が座標 `at` の線で、向き `step` に進むときの、その点より先へ届く最初の列か行。
    const fn reaching(self, at: i64, step: i64) -> i64 {
        if step > 0 {
            let short = if self.high { 0 } else { 1 };
            at.saturating_add(short).saturating_sub(128).saturating_sub(self.half).saturating_add(255) >> 8
        } else {
            let short = if self.low { 0 } else { 1 };
            at.saturating_sub(short).saturating_sub(128).saturating_add(self.half) >> 8
        }
    }
}

/// 左と下から数えた窓の座標 `place` の、Direct3D の格子の点。
///
/// # 契約
/// - 後: 1/256 画素の最も近い所 (ちょうど半分は偶数) @test(axis_lines_leave_their_diamonds)
#[must_use]
pub(crate) fn snapped([x, y]: [f64; 2]) -> Spot {
    let count = |at: f64| Sub(whole((at * 256.0).round_ties_even()));
    Spot { x: count(x), y: count(y) }
}

impl Stroke {
    /// 点 `from` から `to` への縦か横の太さ 1 の線。`flipped` は面の行が Direct3D と逆向きか (既定のフレームバッファー)。
    ///
    /// # 契約
    /// - 拒む: 縦でも横でもない線と、二つの点が同じ線は `None`
    /// - 後: 線分が菱形に入り、終わりの点が中に無い画素 @test(axis_lines_leave_their_diamonds)
    #[must_use]
    pub fn on_axis(from: Spot, to: Spot, flipped: bool) -> Option<Stroke> {
        let upright = match (from.x == to.x, from.y == to.y) {
            (true, false) => true,
            (false, true) => false,
            (true, true) | (false, false) => return None,
        };
        let (ends, side) = if upright { ([from.y, to.y], from.x) } else { ([from.x, to.x], from.y) };
        // 境目のちょうど上は、縦の線では左の列、横の線では Direct3D で上の行。
        let below = if !upright && flipped { side.0 } else { side.0.saturating_sub(1) };
        let minor = Sub(below).pixel();
        let off = side.past(Sub::center(minor));
        let half = 128_i64.saturating_sub(off.saturating_abs());
        let chord = if half == 0 {
            Chord { half, low: true, high: true }
        } else if upright {
            Chord { half, low: flipped, high: !flipped }
        } else {
            let under = if flipped { off < 0 } else { off > 0 };
            Chord { half, low: under, high: under }
        };
        let [start, end] = ends;
        let along = end.past(start);
        let (step, length) = (along.signum(), along.saturating_abs());
        let across = Sub::center(minor).0.saturating_mul(length);
        Some(Stroke { upright, ends, step, from: chord.reaching(start.0, step), to: chord.reaching(end.0, step), length, drift: 0, across, width: Width::Pixels(1) })
    }
}
