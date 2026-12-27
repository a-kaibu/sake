//! タップで行を足し合わせる。

use super::*;

/// 詰めた一行のバイト数 (0 にはしない)。
pub(super) struct Row {
    /// バイト数。
    pub(super) bytes: usize,
}

impl Row {
    /// 幅 `width` の一行。
    ///
    /// # 契約
    /// - 後: `width` 画素を詰めたバイト数 @test(pictures_match_the_measured_rules)
    pub(super) fn new(format: Format, width: u32) -> Row {
        // 幅は 2^24 までなので、一行は 2^27 バイトまで。
        let [a, b, c, d, ..] = format.row_bytes(width).to_le_bytes();
        Row { bytes: index(u32::from_le_bytes([a, b, c, d])).max(1) }
    }
}

/// `y` 番目の行。
///
/// # 契約
/// - 後: その行。無ければ空 @test(pictures_match_the_measured_rules)
pub(super) fn line<T>(rows: &[Vec<T>], y: usize) -> &[T] {
    rows.get(y).map(Vec::as_slice).absent(Absent::PastEnd, &[])
}

/// 0 から 255 の値の、下の 16 ビット。
///
/// # 契約
/// - 前: 0 から 65535
/// - 後: 同じ値 @kani(sums_are_held_to_bytes)
pub(super) const fn byte(value: i32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 透明度を掛けた 16 ビットの値から、掛ける前の値を求める。
///
/// # 契約
/// - 後: 65536 倍を透明度で割って切り捨て、65535 で止めた値。透明なら 0 @kani(halves_multiply_and_divide)
pub(super) fn divided(value: u16, alpha: u16) -> u16 {
    let quotient = u32::from(value).wrapping_shl(16).checked_div(u32::from(alpha)).absent(Absent::DividedByZero, 0).min(0xffff);
    let [low, high, _, _] = quotient.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 単精度の和を、`top` までの整数にする。
///
/// # 契約
/// - 後: 0 より小さければ 0、`top` 以上なら `top`、間は単精度で 0.5 を足して切り捨てた値 @test(pictures_match_the_measured_rules)
pub(super) fn rounded(value: f32, top: u16) -> u16 {
    if value < 0.0 {
        return 0;
    }
    if value >= f32::from(top) {
        return top;
    }
    let [low, high, _, _] = whole(f64::from(value + 0.5)).to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// 一行 (番目 `first` から始まる) の、出力の画素 `taps` の色 `channel` の和。
///
/// # 契約
/// - 後: 重さと値の積を順に足した和。`lanes` で五つ以上なら四つの列に分けて足し、余りの二つを列 0 と 1 に、最後の一つを列 0 に足して、(0 + 2) + (1 + 3) @test(pictures_match_the_measured_rules)
pub(super) fn summed(taps: &[Tap<f32>], first: u32, row: &[u16], channels: usize, channel: usize, lanes: bool) -> f32 {
    let value = |tap: &Tap<f32>| tap.weight * f32::from(sample(row, tap.at.wrapping_sub(first), channels, channel));
    let mut sums = [0.0_f32; 4];
    if !lanes || taps.len() < 5 {
        let mut sum = 0.0;
        for tap in taps {
            sum += value(tap);
        }
        return sum;
    }
    let (groups, rest) = taps.as_chunks::<4>();
    for group in groups {
        for (sum, tap) in sums.iter_mut().zip(group) {
            *sum += value(tap);
        }
    }
    for pair in rest.chunks(2) {
        for (sum, tap) in sums.iter_mut().zip(pair) {
            *sum += value(tap);
        }
    }
    let [a, b, c, d] = sums;
    (a + c) + (b + d)
}

/// 並びの画素 `at` の色 `channel` の値。
///
/// # 契約
/// - 後: その値。並びの外なら 0 @test(pictures_match_the_measured_rules)
pub(super) fn sample(row: &[u16], at: u32, channels: usize, channel: usize) -> u16 {
    row.get(index(at).wrapping_mul(channels).wrapping_add(channel)).copied().absent(Absent::PastEnd, 0)
}

/// 0 から 255 で止めた値。
///
/// # 契約
/// - 後: 0 から 255 @kani(sums_are_held_to_bytes)
pub(super) const fn held(value: i32) -> i32 {
    if value < 0 {
        0
    } else if value > 255 {
        255
    } else {
        value
    }
}

/// 32 ビットの値の上の 16 ビット。
///
/// # 契約
/// - 後: 65536 で割って切り捨てた値 @kani(halves_multiply_and_divide)
pub(super) const fn high_half(value: u32) -> u16 {
    let [_, _, low, high] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}
