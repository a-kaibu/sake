//! 滑らかな線の画素 (GL_LINE_SMOOTH。kikizake の opengl の raster-mode-*・raster-open-*・line-aa-wide-*・line-smooth-blend-*、
//! Windows 実機)。

use sake_num::{Absent, OrAbsent};
use crate::number::{narrow, octet, truncated};
use crate::shape::corner::{Corner, zip};
use crate::shape::fill::low;
use crate::shape::smooth::{Place, biased, cut, single, unbiased};

mod marks;

pub use marks::{Fleck, Speck, upper};
pub(crate) use marks::{flecks, specks};
#[cfg(test)]
use marks::split;

/// 2 の 31 乗。
const HALF_WORD: f32 = 2_147_483_648.0;

/// 滑らかな線の端。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// 切り取りの座標。
    pub clip: [f32; 4],
    /// 成分の倍率を掛けた色。
    pub color: [f32; 4],
}

impl End {
    /// 角 `corner` の、倍率 `scales` を掛けた色の端。
    ///
    /// # 契約
    /// - 後: 色だけが倍率を掛けた値 @test(threads_are_cut_by_the_view)
    #[must_use]
    pub fn new(corner: &Corner, scales: [f32; 4]) -> End {
        End { clip: corner.clip, color: zip(corner.color, scales, |color, scale| color * scale) }
    }
}

/// 見える範囲の面 `wall` (0 から 5) の、座標 `clip` の内側への長さと、外にあるか。
///
/// # 契約
/// - 後: 左・右・下・上・手前・奥の順。外かは w と座標を直に比べる @test(threads_are_cut_by_the_view)
fn wall([x, y, z, w]: [f32; 4], wall: u8) -> (f32, bool) {
    let along = match wall >> 1 {
        0 => x,
        1 => y,
        _ => z,
    };
    if wall & 1 == 0 { (along + w, -w > along) } else { (w - along, along > w) }
}

/// 線 `ends` を見える範囲で切る。
///
/// # 契約
/// - 拒む: 一つの面の外に両端があれば `None`
/// - 後: 切った線の両端と、それぞれが初めに見える範囲の外にあったか @test(threads_are_cut_by_the_view)
#[must_use]
pub fn within(ends: [End; 2]) -> Option<([End; 2], [bool; 2])> {
    let outside = |end: End| (0..6).map(move |at| wall(end.clip, at).1);
    let [first, second] = ends;
    if outside(first).zip(outside(second)).any(|(first, second)| first && second) {
        return None;
    }
    let mut held = ends;
    for (at, is_out) in (0..6).zip(outside(first).zip(outside(second)).map(|(first, second)| first || second)) {
        if !is_out {
            continue;
        }
        let [a, b] = held;
        let [(before, _), (after, _)] = [a, b].map(|end| wall(end.clip, at));
        let toward = |outside: End, inside: End, far: f32, near: f32| {
            let t = near / (near - far);
            let mix = |outside: f32, inside: f32| (outside - inside) * t + inside;
            End { clip: zip(outside.clip, inside.clip, mix), color: zip(outside.color, inside.color, mix) }
        };
        held = match (before < 0.0, after < 0.0) {
            (true, true) => return None,
            (false, false) => held,
            (true, false) => [toward(a, b, before, after), b],
            (false, true) => [a, toward(b, a, after, before)],
        };
    }
    Some((held, [outside(first).any(|out| out), outside(second).any(|out| out)]))
}

/// 破線の模様の、線の始まる所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Phase {
    /// 模様の番号 (0 から 15)。
    position: u8,
    /// 繰り返しの中の番号。
    count: u8,
}

/// 滑らかな線の破線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dashes {
    /// 模様。
    pub pattern: u16,
    /// 繰り返し (1 から 255)。
    pub factor: u8,
    /// 線の始まる所。
    pub phase: Phase,
}

impl Dashes {
    /// 線の始まりから `length` の所の画素の、模様に残る割合。
    ///
    /// # 契約
    /// - 後: 0 から 1。隣り合う二つのビットを、画素の掛かる割合で混ぜたもの @test(dashes_blend_neighbouring_bits)
    fn keeps(self, length: f32) -> f32 {
        let factor = f32::from(self.factor);
        let start = (f32::from(self.phase.position) * factor + f32::from(self.phase.count)) - 0.5;
        let at = start + if length > 0.5 { length } else { 0.5 };
        let low = cut(at.floor());
        let (share, inverse) = (at - single(low), 1.0 / factor);
        let bit = |number: i64| if self.pattern >> (cut(single(number) * inverse) & 15) & 1 != 0 { 1.0 } else { 0.0 };
        bit(low) * (1.0 - share) + bit(low.saturating_add(1)) * share
    }

    /// 点 `from` から `to` への線の、次の線の始まる所。
    ///
    /// # 契約
    /// - 後: 切り上げた長さだけ進んだ所 @test(dashes_blend_neighbouring_bits)
    #[must_use]
    pub fn after(&self, from: Place, to: Place) -> Phase {
        let steps = cut(length(from, to).ceil());
        let factor = i64::from(self.factor);
        let position = i64::from(self.phase.position).saturating_add(steps.checked_div(factor).absent(Absent::DividedByZero, 0)) & 15;
        let count = i64::from(self.phase.count).saturating_add(steps).checked_rem(factor).absent(Absent::DividedByZero, 0);
        Phase { position: octet(low(position)), count: octet(low(count)) }
    }
}

/// 二つの点の間の長さ。
///
/// # 契約
/// - 後: 単精度の二乗の和の、倍精度の平方根 @test(dashes_blend_neighbouring_bits)
fn length(from: Place, to: Place) -> f32 {
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    narrow(f64::from(dx * dx + dy * dy).sqrt())
}

/// 滑らかな線の太さ。
///
/// # 契約
/// - 後: 0.5 から 10 に止めて 1/8 に丸めた太さ @test(threads_fade_at_their_sides)
#[must_use]
pub(crate) fn thickness(width: f32) -> f32 {
    if width <= 0.5 {
        0.5
    } else if width >= 10.0 {
        10.0
    } else {
        0.5 + ((width - 0.5) / 0.125 + 0.5).trunc() * 0.125
    }
}

/// 線に沿って一画素ずつ歩くものの、今の所。
#[derive(Clone, Copy, Debug)]
struct Step {
    /// 列と上からの行 ([`biased`])。
    at: [i64; 2],
    /// 線の始まりからの、線に沿った長さ。
    along: f32,
    /// 線からの、線を横切る長さ。
    aside: f32,
    /// 短い向きの端数 (2 の -31 乗)。
    fraction: u32,
}

impl Step {
    /// 線の始まりより半画素も手前ではないか。
    ///
    /// # 契約
    /// - 後: 半画素手前より先なら真。数でない値は偽 @test(threads_start_half_a_pixel_before)
    fn is_ahead(&self) -> bool {
        self.along > -0.5
    }

    /// 線の始まりより半画素以上手前か。
    ///
    /// # 契約
    /// - 後: 半画素以上手前なら真。数でない値は偽 @test(threads_start_half_a_pixel_before)
    fn is_behind(&self) -> bool {
        self.along <= -0.5
    }
}

/// 一歩の動き。
#[derive(Clone, Copy, Debug)]
struct Pace {
    /// 列と行。
    by: [i64; 2],
    /// 線に沿った長さ。
    along: f32,
    /// 線を横切る長さ。
    aside: f32,
}

/// 線の歩き方。
#[derive(Clone, Copy, Debug)]
struct Gait {
    /// 斜めの一歩。
    big: Pace,
    /// 真っ直ぐの一歩。
    little: Pace,
    /// 一歩ごとの端数。
    slope: u32,
}

impl Gait {
    /// 端数 `fraction` の歩き方。桁あふれなら斜め。
    ///
    /// # 契約
    /// - 後: 一番上のビットが立っていれば斜めの一歩 @test(threads_fade_at_their_sides)
    const fn pace(&self, fraction: u32) -> Pace {
        if fraction >> 31 == 0 { self.little } else { self.big }
    }

    /// 先へ一歩。
    ///
    /// # 契約
    /// - 後: 端数に傾きを足し、桁あふれなら斜めに進む @test(threads_fade_at_their_sides)
    fn ahead(&self, step: &mut Step) {
        let fraction = step.fraction.wrapping_add(self.slope);
        let Pace { by: [right, down], along, aside } = self.pace(fraction);
        let [x, y] = step.at;
        *step = Step { at: [x.saturating_add(right), y.saturating_add(down)], along: step.along + along, aside: step.aside + aside, fraction: fraction & 0x7fff_ffff };
    }

    /// 後ろへ一歩。
    ///
    /// # 契約
    /// - 後: 端数から傾きを引き、足りなければ斜めに戻る @test(threads_fade_at_their_sides)
    fn back(&self, step: &mut Step) {
        let fraction = step.fraction.wrapping_sub(self.slope);
        let Pace { by: [right, down], along, aside } = self.pace(fraction);
        let [x, y] = step.at;
        *step = Step { at: [x.saturating_sub(right), y.saturating_sub(down)], along: step.along - along, aside: step.aside - aside, fraction: fraction & 0x7fff_ffff };
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
/// 乱数の入力で性質を確かめる。
mod random;
