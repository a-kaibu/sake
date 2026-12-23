//! 出力の画素ごとの、読む源の画素と重さ。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::linear::{narrow, whole};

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
    ///
    /// 篩型で絞らない: 番目はどの値でも
    #[flux_rs::spec(fn(Self) -> core::ops::Range<u32>)]
    const fn made(self) -> core::ops::Range<u32> {
        self.start..self.start.wrapping_add(self.count)
    }

    /// 源の番目を、端の画素で止める。
    ///
    /// # 契約
    /// - 後: 0 から終わりの番目まで @kani(taps_stay_inside_the_picture)
    ///
    /// 篩型で絞らない: 番目はどの値でも (端で止める)
    #[flux_rs::spec(fn(Self, i64) -> u32)]
    fn edge(self, at: i64) -> u32 {
        let [a, b, c, d, ..] = at.clamp(0, i64::from(self.from.saturating_sub(1))).to_le_bytes();
        u32::from_le_bytes([a, b, c, d])
    }
}

/// 出力の画素 `at` の中心の、源での位置 (下 16 ビットが端数)。
///
/// # 契約
/// - 後: 一画素の幅を切り捨てて求めた中心から半画素を引いた位置 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 長さはどの値でも (0 の長さは 1 とみなす)
#[flux_rs::spec(fn(Side, u32) -> i64)]
pub(super) fn center(side: Side, at: u32) -> i64 {
    let step = i64::from(side.from).wrapping_shl(16).checked_div(i64::from(side.to)).unwrap_or(0);
    (i64::from(at).wrapping_mul(2).wrapping_add(1).wrapping_mul(step) >> 1).wrapping_sub(0x8000)
}

/// 位置 `place` の線形の補間が読む、二つの画素。
///
/// # 契約
/// - 後: 位置の左と右の画素。絵の端で止める @kani(taps_stay_inside_the_picture)
///
/// 篩型で絞らない: 位置はどの値でも (端で止める)
#[flux_rs::spec(fn(Side, i64) -> [u32; _])]
pub(super) fn lines(side: Side, place: i64) -> [u32; 2] {
    [side.edge(place >> 16), side.edge((place >> 16).wrapping_add(1))]
}

/// 位置 `place` の三次の補間が読む、四つの画素。
///
/// # 契約
/// - 後: 位置の左の二つと右の二つの画素。絵の端で止める @kani(taps_stay_inside_the_picture)
///
/// 篩型で絞らない: 位置はどの値でも (端で止める)
#[flux_rs::spec(fn(Side, i64) -> [u32; _])]
pub(super) fn curves(side: Side, place: i64) -> [u32; 4] {
    let at = place >> 16;
    [side.edge(at.wrapping_sub(1)), side.edge(at), side.edge(at.wrapping_add(1)), side.edge(at.wrapping_add(2))]
}

/// 出力の画素 `at` の左 (上) の端の下にある画素。
///
/// # 契約
/// - 後: 番目 × 源 ÷ 出力 を切り捨てた番目 @kani(areas_cover_the_output_pixel)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side, u32) -> u32)]
pub(super) fn first_row(side: Side, at: u32) -> u32 {
    side.edge(i64::from(at).wrapping_mul(i64::from(side.from)).checked_div(i64::from(side.to)).unwrap_or(0))
}

/// 出力の画素 `at` に写る、初めと終わりの画素。
///
/// # 契約
/// - 後: 左の端の下の画素から、右の端を含む画素まで @kani(areas_cover_the_output_pixel)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side, u32) -> (u32, u32))]
pub(super) fn areas(side: Side, at: u32) -> (u32, u32) {
    (first_row(side, at), last_row(side, at))
}

/// 出力の画素 `at` の右 (下) の端を含む画素。
///
/// # 契約
/// - 後: (番目 + 1) × 源 ÷ 出力 を切り上げて 1 を引いた番目 @kani(areas_cover_the_output_pixel)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side, u32) -> u32)]
fn last_row(side: Side, at: u32) -> u32 {
    let end = i64::from(at).wrapping_add(1).wrapping_mul(i64::from(side.from)).wrapping_sub(1);
    side.edge(end.checked_div(i64::from(side.to)).unwrap_or(0))
}

/// 位置 (下 16 ビットが端数) の端数。
///
/// # 契約
/// - 後: 下の 16 ビット @kani(taps_stay_inside_the_picture)
///
/// 篩型で絞らない: 全ての値を受ける
#[flux_rs::spec(fn(i64) -> u16)]
const fn fraction(place: i64) -> u16 {
    let [low, high, ..] = place.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 最近傍の番目: 出力の画素の右 (下) の端の下にある画素。
///
/// # 契約
/// - 後: 出力ごとに、(番目 + 1) × 源 ÷ 出力 を切り上げて 1 を引いた番目 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side) -> Vec<u32>)]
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
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side) -> Vec<[Tap<i32>; _]>)]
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
///
/// 篩型で絞らない: 位置はどの値でも (端で止める)
#[flux_rs::spec(fn(Side, i64) -> [Tap<i32>; _])]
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
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side) -> Vec<[Tap<i32>; _]>)]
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
///
/// 篩型で絞らない: 位置はどの値でも (端で止める)
#[flux_rs::spec(fn(Side, i64) -> [Tap<i32>; _])]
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
///
/// 篩型で絞らない: 距離はどの値でも (折り返すだけ)
#[flux_rs::spec(fn(i32) -> i32)]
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

/// 面積の平均の重さ: 源は画素の初めの値から次の画素の値へ線形に変わるとみなし、出力の画素に写る範囲を平均する。
///
/// # 契約
/// - 後: 整数の重さに、源と出力の長さの積の逆数を単精度で掛けた重さ。読む画素は初めて現れた順 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side) -> Vec<Vec<Tap<f32>>>)]
pub(super) fn fant(side: Side) -> Vec<Vec<Tap<f32>>> {
    // 源の画素の幅を `to`、出力の画素の幅を `from` とする整数の目盛りで、二つの列の境目を順にたどる。積は 2^48 まで。
    let (inner, outer) = (u64::from(side.to), u64::from(side.from));
    let part = 1.0 / real(outer.wrapping_mul(inner));
    let mut made = Vec::new();
    for at in side.made() {
        let start = u64::from(at).wrapping_mul(outer);
        let mut pixel = start.checked_div(inner).unwrap_or(0);
        // 源の画素の残りと、出力の画素の残り。
        let mut rest = inner.wrapping_sub(start.wrapping_sub(pixel.wrapping_mul(inner)));
        let mut left = outer;
        let mut taps: Vec<Tap<u64>> = Vec::new();
        while left > 0 && inner > 0 {
            let step = rest.min(left);
            let (near, next) = (side.edge(pixel.cast_signed()), side.edge(pixel.cast_signed().wrapping_add(1)));
            put(&mut taps, near, rest.wrapping_mul(step));
            put(&mut taps, next, inner.wrapping_sub(rest).wrapping_mul(step));
            left = left.wrapping_sub(step);
            rest = inner;
            pixel = pixel.wrapping_add(1);
        }
        let mut weighed = Vec::with_capacity(taps.len());
        for tap in taps {
            weighed.push(Tap { at: tap.at, weight: real(tap.weight) * part });
        }
        made.push(weighed);
    }
    made
}

/// 番目 `at` の重さを足す。初めての番目なら終わりに加える。
///
/// # 契約
/// - 後: `at` の重さが `weight` だけ増えた並び @test(pictures_match_the_measured_rules)
/// - 変える: taps
///
/// 篩型で絞らない: 重さはどの値でも
#[flux_rs::spec(fn(&mut Vec<Tap<u64>>, u32, u64))]
fn put(taps: &mut Vec<Tap<u64>>, at: u32, weight: u64) {
    // 番目は減らないので、同じ番目があるなら終わりの二つのどちらか。
    for tap in taps.iter_mut().rev().take(2) {
        if tap.at == at {
            tap.weight = tap.weight.wrapping_add(weight);
            return;
        }
    }
    taps.push(Tap { at, weight });
}

/// 整数に最も近い単精度。
///
/// # 契約
/// - 前: 2^53 まで
/// - 後: 最も近い単精度 (中央は偶数) @test(reals_are_the_nearest)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(u64) -> f32)]
fn real(value: u64) -> f32 {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    let (low, high) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]));
    narrow(f64::from(high) * 4_294_967_296.0 + f64::from(low))
}

/// 符号つきの整数に最も近い単精度。
///
/// # 契約
/// - 後: 最も近い単精度 (中央は偶数) @test(reals_are_the_nearest)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(i64) -> f32)]
fn signed(value: i64) -> f32 {
    let size = real(value.unsigned_abs());
    if value < 0 { -size } else { size }
}

/// 高品質の三次の、距離 `far` の重さ (`part` は半径の逆数)。
///
/// # 契約
/// - 後: 距離 0 は 1。他は距離と逆数の積の三次の重さ (a = -1/2) を、単精度で一つずつ計算した値。2 以上は 0 @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
#[flux_rs::spec(fn(f32, f32) -> f32)]
fn kernel(far: f32, part: f32) -> f32 {
    let far = far.abs() * part;
    if far >= 2.0 {
        0.0
    } else if far < 1.0 {
        ((1.5 * far - 2.5) * far) * far + 1.0
    } else {
        ((-0.5 * far + 2.5) * far - 4.0) * far + 2.0
    }
}

/// 高品質の三次の、一つの辺の計算。
#[derive(Clone, Copy, Debug)]
struct Wide {
    /// 源と出力の長さの比。
    scale: f32,
    /// 重さの広がり。
    radius: f32,
    /// 重さを求める画素の数。
    reach: u32,
    /// 読む画素の数。
    slots: u32,
}

impl Wide {
    /// 辺 `side` の計算。
    ///
    /// # 契約
    /// - 後: 縮めるなら比に合わせて広がり、読む数は源の長さまで @test(pictures_match_the_measured_rules)
    ///
    /// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
    #[flux_rs::spec(fn(Side) -> Self)]
    fn of(side: Side) -> Wide {
        let scale = real(u64::from(side.from)) / real(u64::from(side.to));
        let radius = if scale > 1.0 { scale } else { 1.0 };
        // 比は 2^24 までなので、読む数は 2^26 と 1 まで。
        let reach = if side.from < side.to { 6 } else { whole(f64::from(((scale + scale) + (scale + scale)).ceil())).wrapping_add(1) };
        Wide { scale, radius, reach, slots: reach.min(side.from) }
    }

    /// 出力の画素 `at` の中心と、重さの初めの番目と、読む初めの番目。
    ///
    /// # 契約
    /// - 後: 読む初めの番目は、窓が源の中に収まる所 @test(high_quality_windows_stay_inside)
    ///
    /// 篩型で絞らない: 浮動小数の範囲は篩型で書けない
    #[flux_rs::spec(fn(Self, Side, u32) -> (f32, i64, i64))]
    fn place(self, side: Side, at: u32) -> (f32, i64, i64) {
        let center = (real(u64::from(at)) + 0.5) * self.scale;
        // 初めの番目は -(2^25) 以上なので、2^26 を足して切り捨てる。
        let first = i64::from(whole(f64::from((center - (self.radius + self.radius)).floor()) + 67_108_864.0)).wrapping_sub(0x400_0000);
        (center, first, first.min(i64::from(side.from).wrapping_sub(i64::from(self.slots))).max(0))
    }
}

/// 出力の画素 `at` の高品質の三次が読む画素。
///
/// # 契約
/// - 後: [`high_quality`] の重さの番目の全て @test(high_quality_windows_stay_inside)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side, u32) -> core::ops::RangeInclusive<u32>)]
pub(super) fn windows(side: Side, at: u32) -> core::ops::RangeInclusive<u32> {
    let wide = Wide::of(side);
    let (_, _, start) = wide.place(side, at);
    side.edge(start)..=side.edge(start.wrapping_add(i64::from(wide.slots)).wrapping_sub(1))
}

/// 高品質の三次の重さ: 縮めるなら比に合わせて広がり、窓は源の中に収める。
///
/// # 契約
/// - 後: 窓の番目の順の重さ。端の外の重さは端の画素に足し、和で割る @test(pictures_match_the_measured_rules)
///
/// 篩型で絞らない: 長さはどの値でも (端で止める)
#[flux_rs::spec(fn(Side) -> Vec<Vec<Tap<f32>>>)]
pub(super) fn high_quality(side: Side) -> Vec<Vec<Tap<f32>>> {
    let wide = Wide::of(side);
    let Wide { radius, reach, slots, .. } = wide;
    let part = 1.0 / radius;
    let mut made = Vec::new();
    for at in side.made() {
        let (center, first, start) = wide.place(side, at);
        let base = signed(first) + 0.5;
        let mut taps = Vec::new();
        for slot in 0..slots {
            taps.push(Tap { at: side.edge(start.wrapping_add(i64::from(slot))), weight: 0.0_f32 });
        }
        let mut sum = 0.0;
        for step in 0..reach {
            let weight = kernel((real(u64::from(step)) + base) - center, part);
            let slot = i64::from(side.edge(first.wrapping_add(i64::from(step)))).wrapping_sub(start);
            let [a, b, c, d, ..] = slot.clamp(0, i64::from(slots.saturating_sub(1))).to_le_bytes();
            let slot = u32::from_le_bytes([a, b, c, d]);
            if let Some(tap) = taps.get_mut(crate::place::index(slot)) {
                tap.weight += weight;
            }
            sum += weight;
        }
        if sum > 0.0 {
            for tap in &mut taps {
                tap.weight /= sum;
            }
        }
        made.push(taps);
    }
    made
}
