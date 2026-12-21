//! 文字の色の混ぜ方: 色ごとの濃さ (0 から 6) で、文字の色と下の色をガンマ 1.2 の直線の空間で混ぜる。
//!
//! CI の Windows (コントラスト 1200、`SPI_GETFONTSMOOTHINGCONTRAST` の答えと同じ) の画素で測った。直線の値は 256 段の表で、
//! 混ぜる重みは 1024 分のいくつか。三色とも全て灯る画素は表を通さず文字の色のまま。

use super::bits::{FULL, Levels};
use crate::win::gdi32::surface::Rgb;

/// 濃さ 0 から 6 の、文字の色の重み (1024 分のいくつか)。
const SHARES: [i32; 7] = [0, 171, 341, 512, 682, 853, 1024];

/// `value` のべき `power`。
///
/// # 契約
/// - 後: `value` を `power` 回掛けた値 (128 ビットを超えれば折り返す。表の引数では超えない)
///
/// 篩型で絞らない: 掛けるだけ
#[flux_rs::spec(fn(u128, u32) -> u128)]
const fn power(value: u128, times: u32) -> u128 {
    value.wrapping_pow(times)
}

/// `(2 r - 1)^degree * scale <= whole` を満たす最も大きい 255 以下の `r` (満たす r が無ければ 0)。
///
/// # 契約
/// - 後: 条件を満たす最大の r。r が増えると左辺も増える @test(the_tables_are_the_rounded_powers)
///
/// 篩型で絞らない: 比べるだけ
#[flux_rs::spec(fn(u32, u128, u128) -> u8)]
const fn rounded_root(degree: u32, scale: u128, whole: u128) -> u8 {
    let mut root = 0u8;
    let mut twice_less_one = 1u128;
    while root < u8::MAX && power(twice_less_one, degree).wrapping_mul(scale) <= whole {
        root = root.wrapping_add(1);
        twice_less_one = twice_less_one.wrapping_add(2);
    }
    root
}

/// 色の値 `v` (0 から 255) の直線の値: 255 (v / 255)^1.2 を近い整数に。
const LINEAR: [u8; 256] = table(true);
/// 直線の値 `v` の色の値: 255 (v / 255)^(5/6) を近い整数に。
const CURVED: [u8; 256] = table(false);

/// [`LINEAR`] (`linear`) か [`CURVED`] の表。
///
/// # 契約
/// - 後: 255 倍の式を整数のべきに直した比べ ([`rounded_root`]) で決めた値 @test(the_tables_are_the_rounded_powers)
///
/// 篩型で絞らない: 表の全てを決める
#[flux_rs::spec(fn(bool) -> [u8; 256])]
const fn table(linear: bool) -> [u8; 256] {
    let mut out = [0u8; 256];
    let mut rest: &mut [u8] = &mut out;
    let mut value = 0u128;
    while let Some((slot, tail)) = rest.split_first_mut() {
        // r = 255 (v/255)^(6/5) は (2r - 1)^5 255 <= 32 v^6、r = 255 (v/255)^(5/6) は (2r - 1)^6 <= 64 255 v^5。
        *slot = if linear { rounded_root(5, 255, power(value, 6).wrapping_mul(32)) } else { rounded_root(6, 1, power(value, 5).wrapping_mul(16320)) };
        rest = tail;
        value = value.wrapping_add(1);
    }
    out
}

/// 一つの色の文字の値 `ink` と下の値 `under` を、濃さ `level` で混ぜる。
///
/// # 契約
/// - 後: 直線の値の差に [`SHARES`] の重みを掛け、1024 で割って近い整数に丸めたものを足し、色の値へ戻した値。濃さが表の外なら `ink` @test(the_mix_matches_the_measured_pairs)
///
/// 篩型で絞らない: 濃さは表を引くだけ
#[flux_rs::spec(fn(u8, u8, u8) -> u8)]
fn mixed(ink: u8, under: u8, level: u8) -> u8 {
    let line = |value: u8| LINEAR.get(usize::from(value)).map_or(0, |line| i32::from(*line));
    let Some(share) = SHARES.get(usize::from(level)) else { return ink };
    let moved = line(ink).wrapping_sub(line(under)).wrapping_mul(*share).wrapping_add(512) >> 10;
    let at = usize::try_from(line(under).wrapping_add(moved)).ok();
    at.and_then(|at| CURVED.get(at)).copied().unwrap_or(ink)
}

/// 文字の色 `ink` と下の色 `under` を、三色の濃さ `levels` (赤, 緑, 青) で混ぜる。
///
/// # 契約
/// - 後: 三色とも最大なら `ink`、三色とも 0 なら `under` のまま。他は色ごとに [`mixed`] の値 (濃さ 0 の色も表を通す) @test(the_mix_matches_the_measured_pairs)
///
/// 篩型で絞らない: 濃さは表を引くだけ
#[flux_rs::spec(fn(Rgb, Rgb, [u8; 3]) -> Rgb)]
pub(in crate::win::gdi32::text) fn mix(ink: Rgb, under: Rgb, levels: Levels) -> Rgb {
    match levels {
        [FULL, FULL, FULL] => ink,
        [0, 0, 0] => under,
        [red, green, blue] => Rgb { red: mixed(ink.red, under.red, red), green: mixed(ink.green, under.green, green), blue: mixed(ink.blue, under.blue, blue) },
    }
}

#[cfg(test)]
mod tests;
