//! 色の表を引く整数の計算。

use super::{CLAMP, LONGEST, WRAP};

/// 二つの色 `ends` を重み `weight` / 256 で混ぜた、256 倍の色。
///
/// # 契約
/// - 後: 丸めない重み付きの和 @kani(d2d_weighted_sums)
#[must_use]
pub fn weighted_sum(colors: [[u32; 4]; 2], weight: u8) -> [u32; 4] {
    let [[a, b, c, d], [e, f, g, h]] = colors;
    let mix = |from: u32, to: u32| from.wrapping_mul(256_u32.wrapping_sub(u32::from(weight))).wrapping_add(to.wrapping_mul(u32::from(weight)));
    [mix(a, e), mix(b, f), mix(c, g), mix(d, h)]
}

/// 24.8 の位置の、整数と重み。
///
/// # 契約
/// - 後: 整数の部分と小数の部分 @kani(d2d_walks)
#[must_use]
pub const fn split(place: i32) -> (i32, u8) {
    let [weight, ..] = place.to_le_bytes();
    (place >> 8, weight)
}

/// 色の表の長さと、外の続け方。
#[derive(Clone, Copy, Debug)]
pub struct Table {
    /// 表の長さ。
    pub length: u32,
    /// D2D1_EXTEND_MODE。
    pub extend: u32,
}

/// 長さ `length` の表の、`at` 番目の色の番号。
///
/// # 契約
/// - 後: 表の中の番号 (長さは 1 から [`LONGEST`] に収める)。端の色を続けるなら近い端、繰り返すなら余り、折り返すなら二周で戻る @kani(d2d_ramp_places)
#[must_use]
pub fn table_place(at: i32, table: Table) -> u32 {
    let Table { length, extend } = table;
    let size = length.clamp(1, LONGEST).cast_signed();
    let last = size.saturating_sub(1);
    let place = match extend {
        CLAMP => at.clamp(0, last),
        WRAP => at.rem_euclid(size),
        _ => {
            let double = size.saturating_mul(2);
            let place = at.rem_euclid(double);
            if place < size { place } else { double.saturating_sub(1).saturating_sub(place) }
        }
    };
    place.max(0).cast_unsigned()
}
