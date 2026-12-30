//! 重なりの重さから、濃さの番号への表。

use super::*;

/// 重みを付けた灯りの数 (0 から 216) の濃さ。
///
/// # 契約
/// - 後: (`sum` × 6 + 108) / 216 の切り捨て。6 を超えれば 6 @kani(gdi_coverage_level)
pub const fn level(sum: u32) -> u8 {
    match sum.saturating_add(18).wrapping_div(36) {
        0 => 0,
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 => 5,
        6.. => FULL,
    }
}

/// 標本を 2 つずつの組に分けた、隣り合う五つの組の灯りの数 (0 から 2) の並べ方の数。
pub(super) const PAIRED: u32 = 243;

/// 五つの組の灯りの数を並べた三進の番号 `code` の、三色の濃さ。色の窓は三つの組で、組一つずつずれる ([`Six::windows`])。
///
/// # 契約
/// - 後: 番号の五つの桁 a・b・c・d・e の (a + b + c, b + c + d, c + d + e) @kani(gdi_folded_levels)
pub(super) const fn shade(code: u32) -> Levels {
    let (a, b, c) = (code % 3, code.wrapping_div(3) % 3, code.wrapping_div(9) % 3);
    let (d, e) = (code.wrapping_div(27) % 3, code.wrapping_div(81) % 3);
    [level_of(a, b, c), level_of(b, c, d), level_of(c, d, e)]
}

/// 三つの組の灯りの数の和の濃さ。
///
/// # 契約
/// - 後: 和。6 を超えれば 6 @kani(gdi_folded_levels)
const fn level_of(first: u32, second: u32, third: u32) -> u8 {
    level(first.saturating_add(second).saturating_add(third).saturating_mul(36))
}

/// 三色の濃さの組の、[`SHADES`] の中の語とビット。
///
/// # 契約
/// - 後: 赤 × 49 + 緑 × 7 + 青を 128 で割った商と、余りの桁だけが立つ語 @kani(gdi_folded_levels)
const fn place([red, green, blue]: Levels) -> (u32, u128) {
    // `u32::from` は定数の関数で使えないので、赤と緑を 8 ビットずつの語に置いて読む。
    let [red, green, blue] = [u32::from_le_bytes([red, 0, 0, 0]), u32::from_le_bytes([green, 0, 0, 0]), u32::from_le_bytes([blue, 0, 0, 0])];
    let at = red.saturating_mul(49).saturating_add(green.saturating_mul(7)).saturating_add(blue);
    (at >> 7, 1u128.wrapping_shl(at & 127))
}

/// Windows の濃さの表にある 115 の組 ([`shade`] の値の全て) の印。
const SHADES: [u128; 3] = {
    let [mut first, mut second, mut third] = [0u128; 3];
    let mut code = 0;
    while code < PAIRED {
        match place(shade(code)) {
            (0, bit) => first |= bit,
            (1, bit) => second |= bit,
            (_, bit) => third |= bit,
        }
        code = code.wrapping_add(1);
    }
    [first, second, third]
};

/// 三色の濃さの組が Windows の表にあるか。
///
/// # 契約
/// - 後: [`shade`] の値のどれかなら真 @kani(gdi_folded_levels)
pub(super) const fn listed(levels: Levels) -> bool {
    let [first, second, third] = SHADES;
    match place(levels) {
        (0, bit) => first & bit != 0,
        (1, bit) => second & bit != 0,
        (2, bit) => third & bit != 0,
        (3.., _) => false,
    }
}

/// 二つの濃さの組の、三色の差の二乗の和。
///
/// # 契約
/// - 後: 差の二乗の和 @kani(gdi_folded_levels)
pub(super) fn apart(one: Levels, other: Levels) -> u32 {
    one.into_iter().zip(other).map(|(one, other)| u32::from(one.abs_diff(other)).pow(2)).sum()
}

/// `levels` に近い方の組。同じ遠さなら赤・緑・青の順に濃さの小さい方。
///
/// # 契約
/// - 後: 二つの組の片方で、([`apart`]、組) の順でどちらより後でもない @kani(gdi_folded_levels)
pub(super) fn nearer(levels: Levels, one: Levels, other: Levels) -> Levels {
    if (apart(levels, other), other) < (apart(levels, one), one) { other } else { one }
}

/// 三色の濃さの組の写し: Windows は濃さを 115 の組 ([`shade`]) の表の番号で持ち、表に無い組は一番近い組にする。
///
/// CI の Windows で測った: 一つの文字の組は MS ゴシックの 932 の全ての文字の 24 と 60 画素と、23 から 200 画素の抜き取り。二つ以上の文字の
/// 重なりは、描く順に、色ごとの和 (6 まで) をその都度この写しにした組で、和 211 通りと三つの重なりの全ての画素が合う
/// (docs/measured/gdi32.md の「重なる文字の濃さ」)。
///
/// # 契約
/// - 後: 表にある組はそのまま、他は三色の差の二乗の和の最も小さい組 (並べば赤・緑・青の順に濃さの小さい組) @test(every_level_goes_to_the_nearest_shade)
#[must_use]
pub fn folded(levels: Levels) -> Levels {
    if listed(levels) {
        return levels;
    }
    let mut best = [0; 3];
    for code in 1..PAIRED {
        best = nearer(levels, best, shade(code));
    }
    best
}
