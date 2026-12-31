//! 出力の画素ごとの、読む源の画素と重さ。

#[cfg(test)]
use fant::real;
pub(crate) use fant::signed;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

use crate::linear::{narrow, whole};

mod fant;

pub(super) use fant::{fant, high_quality, windows};

/// 読む源の画素と、その重さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Tap<W> {
    /// 源の番目。
    pub at: u32,
    /// 重さ。
    pub weight: W,
}

/// 横か縦の一つの辺と、作る出力の範囲。辺の長さは 1 から 2^24。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Side {
    /// 源の長さ。
    pub from: u32,
    /// 出力の長さ。
    pub to: u32,
    /// 作る出力の初めの番目。
    pub start: u32,
    /// 作る出力の数。
    pub count: u32,
}

impl Side {
    /// 作る出力の番目。
    ///
    /// # 契約
    /// - 後: 初めの番目から数だけ @test(parts_are_parts_of_the_whole)
    const fn made(self) -> core::ops::Range<u32> {
        self.start..self.start.wrapping_add(self.count)
    }

    /// 源の番目を、端の画素で止める。
    ///
    /// # 契約
    /// - 後: 0 から終わりの番目まで @kani(taps_stay_inside_the_picture)
    fn edge(self, at: i64) -> u32 {
        let [a, b, c, d, ..] = at.clamp(0, i64::from(self.from.saturating_sub(1))).to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }
}

/// 出力の画素 `at` の中心の、源での位置 (下 16 ビットが端数)。
///
/// # 契約
/// - 後: 一画素の幅を切り捨てて求めた中心から半画素を引いた位置 @test(pictures_match_the_measured_rules)
pub(super) fn center(side: Side, at: u32) -> i64 {
    let step = i64::from(side.from).wrapping_shl(16).checked_div(i64::from(side.to)).absent(Absent::DividedByZero, 0);
    (i64::from(at).wrapping_mul(2).wrapping_add(1).wrapping_mul(step) >> 1).wrapping_sub(0x8000)
}

/// 位置 `place` の線形の補間が読む、二つの画素。
///
/// # 契約
/// - 後: 位置の左と右の画素。絵の端で止める @kani(taps_stay_inside_the_picture)
pub(super) fn lines(side: Side, place: i64) -> [u32; 2] {
    [side.edge(place >> 16), side.edge((place >> 16).wrapping_add(1))]
}

/// 位置 `place` の三次の補間が読む、四つの画素。
///
/// # 契約
/// - 後: 位置の左の二つと右の二つの画素。絵の端で止める @kani(taps_stay_inside_the_picture)
pub(super) fn curves(side: Side, place: i64) -> [u32; 4] {
    let at = place >> 16;
    [side.edge(at.wrapping_sub(1)), side.edge(at), side.edge(at.wrapping_add(1)), side.edge(at.wrapping_add(2))]
}

/// 出力の画素 `at` の左 (上) の端の下にある画素。
///
/// # 契約
/// - 後: 番目 × 源 ÷ 出力 を切り捨てた番目 @kani(areas_cover_the_output_pixel)
pub(super) fn first_row(side: Side, at: u32) -> u32 {
    side.edge(i64::from(at).wrapping_mul(i64::from(side.from)).checked_div(i64::from(side.to)).absent(Absent::DividedByZero, 0))
}

/// 出力の画素 `at` に写る、初めと終わりの画素。
///
/// # 契約
/// - 後: 左の端の下の画素から、右の端を含む画素まで @kani(areas_cover_the_output_pixel)
pub(super) fn areas(side: Side, at: u32) -> (u32, u32) {
    (first_row(side, at), last_row(side, at))
}

/// 出力の画素 `at` の右 (下) の端を含む画素。
///
/// # 契約
/// - 後: (番目 + 1) × 源 ÷ 出力 を切り上げて 1 を引いた番目 @kani(areas_cover_the_output_pixel)
fn last_row(side: Side, at: u32) -> u32 {
    let end = i64::from(at).wrapping_add(1).wrapping_mul(i64::from(side.from)).wrapping_sub(1);
    side.edge(end.checked_div(i64::from(side.to)).absent(Absent::DividedByZero, 0))
}

/// 位置 (下 16 ビットが端数) の端数。
///
/// # 契約
/// - 後: 下の 16 ビット @kani(taps_stay_inside_the_picture)
const fn fraction(place: i64) -> u16 {
    let [low, high, ..] = place.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 最近傍の番目: 出力の画素の右 (下) の端の下にある画素。
///
/// # 契約
/// - 後: 出力ごとに、(番目 + 1) × 源 ÷ 出力 を切り上げて 1 を引いた番目 @test(pictures_match_the_measured_rules)
pub(super) fn nearest(side: Side) -> Vec<u32> {
    let mut taps = Vec::new();
    for at in side.made() {
        taps.push(last_row(side, at));
    }
    taps
}

/// 線形の重さ (256 が 1): 中心の左右の二つの画素。
///
/// # 契約
/// - 後: 端数の上の 8 ビットの重さ。初めの画素より前には出ず、終わりの画素は一つだけで読む @kani(taps_stay_inside_the_picture) @test(pictures_match_the_measured_rules)
pub(super) fn linear(side: Side) -> Vec<[Tap<i32>; 4]> {
    let mut made = Vec::new();
    for at in side.made() {
        made.push(line_taps(side, center(side, at).max(0)));
    }
    made
}

/// 位置 `place` の線形の重さ。
///
/// # 契約
/// - 後: 二つの重さの和は 256。残りの二つは重さ 0 @kani(taps_stay_inside_the_picture)
fn line_taps(side: Side, place: i64) -> [Tap<i32>; 4] {
    let [_, part] = fraction(place).to_le_bytes();
    let [first, second] = lines(side, place);
    // 終わりの画素では二つとも同じ画素なので、重さの和だけが残る。
    let (part, idle) = (i32::from(part), Tap { at: first, weight: 0 });
    [Tap { at: first, weight: 256_i32.wrapping_sub(part) }, Tap { at: second, weight: part }, idle, idle]
}

/// 三次の重さ (65536 が 1): 中心の周りの四つの画素。
///
/// # 契約
/// - 後: 端数を 64 等分に切り捨てた位置の重さ。絵の外は端の画素を読む @kani(taps_stay_inside_the_picture) @test(pictures_match_the_measured_rules)
pub(super) fn cubic(side: Side) -> Vec<[Tap<i32>; 4]> {
    let mut made = Vec::new();
    for at in side.made() {
        made.push(curve_taps(side, center(side, at)));
    }
    made
}

/// 位置 `place` の三次の重さ。
///
/// # 契約
/// - 後: 四つの重さの和は 65536 (丸めの余りは三つ目が持つ) @kani(taps_stay_inside_the_picture)
fn curve_taps(side: Side, place: i64) -> [Tap<i32>; 4] {
    let part = i32::from(fraction(place) >> 10);
    let [left, near, next, right] = curves(side, place);
    let (before, first, after) = (curve(part.wrapping_add(64)), curve(part), curve(128_i32.wrapping_sub(part)));
    let second = 0x1_0000_i32.wrapping_sub(before).wrapping_sub(first).wrapping_sub(after);
    [
        Tap { at: left, weight: before },
        Tap { at: near, weight: first },
        Tap { at: next, weight: second },
        Tap { at: right, weight: after },
    ]
}

/// 距離 `far` / 64 の三次の重さ (a = -1/2、65536 が 1) を最も近い整数 (中央は上) に丸めた値。
///
/// # 契約
/// - 前: 0 から 128
/// - 後: 距離 1 までは 1.5 x^3 - 2.5 x^2 + 1、2 までは -0.5 x^3 + 2.5 x^2 - 4 x + 2 @test(cubic_weights_are_the_curve)
const fn curve(far: i32) -> i32 {
    let square = far.wrapping_mul(far);
    let cube = square.wrapping_mul(far);
    let eighths = if far < 64 {
        cube.wrapping_mul(3).wrapping_sub(square.wrapping_mul(320)).wrapping_add(0x8_0000)
    } else {
        square.wrapping_mul(320).wrapping_sub(cube).wrapping_sub(far.wrapping_mul(0x8000)).wrapping_add(0x10_0000)
    };
    eighths.wrapping_add(4) >> 3
}
