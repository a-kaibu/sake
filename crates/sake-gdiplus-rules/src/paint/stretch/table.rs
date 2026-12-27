//! 核を画素の幅で積分した値 (65536 が全体)。GDI+ の持つ表と同じ値を式で作る。

use super::Kernel;

/// 三角の核の、左端から `at / 128` までの積分。
const fn tent(at: i64) -> i64 {
    let low = at.saturating_add(128);
    let high = 128_i64.saturating_sub(at);
    if at <= -128 {
        0
    } else if at < 0 {
        low.saturating_mul(low).saturating_mul(2)
    } else if at < 128 {
        65536_i64.saturating_sub(high.saturating_mul(high).saturating_mul(2))
    } else {
        65536
    }
}

/// 0 から `last` までの整数の和と、二乗の和と、三乗の和。
const fn powers(last: i64) -> [i64; 3] {
    let next = last.saturating_add(1);
    let sum = last.saturating_mul(next) / 2;
    let squares = sum.saturating_mul(last.saturating_mul(2).saturating_add(1)) / 3;
    [sum, squares, sum.saturating_mul(sum)]
}

/// a=-1 の三次曲線を 128 分の 1 の刻みで取り、2 の 21 乗倍した値の、0 から `last` (-1 から 256) までの和。
const fn half(last: i64) -> i64 {
    let near_last = if last < 127 { last } else { 127 };
    let [_, squares, cubes] = powers(near_last);
    // 1 より内側: x³ - 2·128·x² + 128³。
    let near = cubes.saturating_sub(squares.saturating_mul(256)).saturating_add(near_last.saturating_add(1).saturating_mul(2_097_152));
    if last < 128 {
        return near;
    }
    // 1 より外側: -x³ + 5·128·x² - 8·128²·x + 4·128³。
    let [sum, squares, cubes] = powers(last);
    let [low_sum, low_squares, low_cubes] = powers(127);
    near.saturating_sub(cubes.saturating_sub(low_cubes))
        .saturating_add(squares.saturating_sub(low_squares).saturating_mul(640))
        .saturating_sub(sum.saturating_sub(low_sum).saturating_mul(131_072))
        .saturating_add(last.saturating_sub(127).saturating_mul(8_388_608))
}

/// 三次曲線の、左端から `at / 128` までの刻みの和。右端の値を含む。
const fn cubic(at: i64) -> i64 {
    if at < -256 {
        return 0;
    }
    if at > 256 {
        return 65536;
    }
    let sum = if at < 0 {
        half(256).saturating_sub(half(at.saturating_neg().saturating_sub(1)))
    } else {
        half(256).saturating_sub(2_097_152).saturating_add(half(at))
    };
    sum.saturating_add(2048).div_euclid(4096)
}

/// 核 `kernel` の、距離 `distance` (16.16、核の届く幅を 1 画素ぶんに直したもの) までの積分。
///
/// 三角は 128 分の 1、三次曲線は 128 分の 1 の刻みを 2 画素ぶんまで持つ。
///
/// # 契約
/// - 後: 0 以上の距離で減らず、両端は 0 と 65536 @proptest(sake_gdiplus_rules::paint::stretch::tests::the_ends_are_nothing_and_everything)
pub(super) const fn area(kernel: Kernel, distance: i64) -> i32 {
    let value = match kernel {
        Kernel::Tent => tent(distance.div_euclid(512)),
        Kernel::Cubic => cubic(distance.div_euclid(256)),
    };
    let [low, second, third, high, ..] = value.to_le_bytes();
    i32::from_le_bytes([low, second, third, high])
}
