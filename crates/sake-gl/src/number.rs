//! 倍精度から単精度へ、単精度から整数への変え方。どれもビット列から作る (丸めと範囲の外の値を書き表すため)。

#[cfg(kani)]
mod proofs;

/// 倍精度の指数の、単精度の最も小さい正規の数の値。
const SMALLEST: u64 = 897;

/// 倍精度の値を最も近い単精度の値にする。
///
/// # 契約
/// - 後: 最も近い単精度の値 (中央は偶数)。大きすぎる値は無限大、NaN は NaN @test(doubles_become_the_nearest_singles) @kani(gl_narrow)
#[must_use]
pub const fn narrow(value: f64) -> f32 {
    if value.is_nan() {
        return f32::NAN;
    }
    let sign = if value.is_sign_negative() { 0x8000_0000 } else { 0 };
    let bits = value.to_bits() & (u64::MAX >> 1);
    let exponent = bits >> 52;
    let above = exponent.saturating_sub(SMALLEST);
    if above > 253 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    // 暗黙の 1 を足した仮数から落とすビット数。単精度の正規の数なら 29、それより小さければ指数の足りない分だけ多い。
    let drop = SMALLEST.saturating_sub(exponent).saturating_add(29);
    if exponent == 0 || drop > 53 {
        return f32::from_bits(sign);
    }
    let whole = bits & (u64::MAX >> 12) | 1 << 52;
    // 落とすビットの半分より 1 小さい数と、残るビットの一番下を足すと、中央は偶数へ寄る。繰り上がりは指数に入る。
    let odd = whole >> drop & 1;
    let half = (1u64 << drop.saturating_sub(1)).saturating_sub(1);
    let rounded = whole.saturating_add(half).saturating_add(odd) >> drop;
    let [a, b, c, d, ..] = rounded.saturating_add(above << 23).to_le_bytes();
    f32::from_bits(sign | u32::from_le_bytes([a, b, c, d]))
}

/// 浮動小数点数を x86 の変換命令 (CVTTSS2SI) と同じ整数にする。
///
/// # 契約
/// - 後: 0 へ寄せた整数。範囲の外と NaN は 0x80000000 @test(singles_become_integers_as_measured) @kani(gl_truncated)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f32) -> i32)]
pub const fn truncated(value: f32) -> i32 {
    let bits = value.to_bits();
    let exponent = bits >> 23 & 0xff;
    let whole = bits & 0x007f_ffff | 0x0080_0000;
    let size = match exponent {
        0..127 => 0,
        127..150 => whole >> 150u32.saturating_sub(exponent),
        150..158 => whole << exponent.saturating_sub(150),
        _ => return i32::MIN,
    };
    if value.is_sign_negative() { size.cast_signed().saturating_neg() } else { size.cast_signed() }
}

/// 浮動小数点数を最も近い整数にする。
///
/// # 契約
/// - 後: 四捨五入 (半分は 0 から遠い方) した整数。範囲の外と NaN は 0x80000000 @test(singles_become_integers_as_measured)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f32) -> i32)]
pub const fn nearest(value: f32) -> i32 {
    truncated(value.round())
}

/// 0 以上の倍精度の値を 64 ビットの整数にする。
///
/// # 契約
/// - 後: 0 へ寄せた整数。負の値と NaN は 0、大きすぎる値は最も大きい整数 @test(doubles_become_wide_integers) @kani(gl_wide)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f64) -> u64)]
pub const fn wide(value: f64) -> u64 {
    if value.is_nan() || value.is_sign_negative() {
        return 0;
    }
    let bits = value.to_bits();
    let exponent = bits >> 52;
    let whole = bits & (u64::MAX >> 12) | 1 << 52;
    match exponent {
        0..1023 => 0,
        1023..1075 => whole >> 1075u64.saturating_sub(exponent),
        1075..1087 => whole << exponent.saturating_sub(1075),
        _ => u64::MAX,
    }
}

/// 0 以上の単精度の値を 32 ビットの符号の無い整数にする。
///
/// # 契約
/// - 後: 0 へ寄せた整数。負の値と NaN は 0、大きすぎる値は最も大きい整数 @test(doubles_become_wide_integers)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f32) -> u32)]
pub fn unsigned(value: f32) -> u32 {
    word(wide(f64::from(value)))
}

/// 32 ビットに収めた整数。
///
/// # 契約
/// - 後: 大きすぎる値は最も大きい語 @test(wide_integers_stop_at_the_largest)
///
/// 篩型で絞らない: どの整数でも (端で止める)
#[must_use]
#[flux_rs::spec(fn(u64) -> u32)]
pub const fn word(value: u64) -> u32 {
    let [a, b, c, d, ..] = if value >> 32 == 0 { value } else { u64::MAX }.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 一バイトに収めた整数。
///
/// # 契約
/// - 後: 大きすぎる値は 255 @test(wide_integers_stop_at_the_largest)
///
/// 篩型で絞らない: どの整数でも (端で止める)
#[must_use]
#[flux_rs::spec(fn(u32) -> u8)]
pub const fn octet(value: u32) -> u8 {
    let [low, ..] = if value >> 8 == 0 { value } else { u32::MAX }.to_le_bytes();
    low
}

const _: () = assert!(usize::BITS >= u32::BITS, "32 ビットの語は添字に収まる");

/// 語 `value` の添字。
///
/// # 契約
/// - 後: 同じ数 (添字は 32 ビット以上) @test(wide_integers_stop_at_the_largest)
///
/// 篩型で絞らない: どの語でも
#[must_use]
#[flux_rs::spec(fn(u32) -> usize)]
pub const fn index(value: u32) -> usize {
    let mut bytes = [0; size_of::<usize>()];
    if let Some(low) = bytes.first_chunk_mut::<4>() {
        *low = value.to_le_bytes();
    }
    usize::from_le_bytes(bytes)
}

/// 色やステンシルの番号の値を 32 ビットの語にする。
///
/// # 契約
/// - 後: 0 へ寄せた 32 ビットの整数の語。範囲の外と NaN は 0x80000000 @test(doubles_become_wide_integers) @kani(gl_index_word)
///
/// 篩型で絞らない: どの語もありうる
#[must_use]
#[flux_rs::spec(fn(f64) -> u32)]
pub const fn index_word(value: f64) -> u32 {
    if value.is_nan() {
        return 0x8000_0000;
    }
    let size = word(wide(value.abs()));
    if size > 0x7fff_ffff { 0x8000_0000 } else if value.is_sign_negative() { size.wrapping_neg() } else { size }
}

/// 色の番号 `index` の整数の部分を下の 8 ビットにする。
///
/// # 契約
/// - 後: 0 から 256 未満なら同じ値。負なら 256 を法とする値。32 ビットの整数に入らない番号は、-2 の 31 乗を引いた値 @test(indexes_wrap_at_256) @test(sake::guests gldraw::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの渡すどの値でも
#[must_use]
#[flux_rs::spec(fn(f32) -> f32)]
pub fn wrapped_index(index: f32) -> f32 {
    let held = truncated(index);
    let part = index - narrow(f64::from(held));
    let (held, part) = if part < 0.0 { (held.wrapping_sub(1), part + 1.0) } else { (held, part) };
    let [low, ..] = held.to_le_bytes();
    part + f32::from(low)
}

/// 倍精度の値を 64 ビットの符号のある整数にする。
///
/// # 契約
/// - 後: 0 へ寄せた整数。NaN は 0、範囲の外は端の整数 @test(signed_integers_go_both_ways)
///
/// 篩型で絞らない: どの整数もありうる
#[must_use]
#[flux_rs::spec(fn(f64) -> i64)]
pub const fn whole(value: f64) -> i64 {
    let size = wide(value.abs());
    let size = if size > u64::MAX >> 1 { i64::MAX } else { size.cast_signed() };
    if value.is_sign_negative() { size.saturating_neg() } else { size }
}

/// 整数を倍精度の値にする。
///
/// # 契約
/// - 後: 2 の 53 乗までは同じ値、他は最も近い値 @test(signed_integers_go_both_ways)
///
/// 篩型で絞らない: どの整数でも
#[must_use]
#[flux_rs::spec(fn(i64) -> f64)]
pub fn real(value: i64) -> f64 {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    f64::from(i32::from_le_bytes([e, f, g, h])) * 4_294_967_296.0 + f64::from(u32::from_le_bytes([a, b, c, d]))
}

#[cfg(test)]
mod tests {
    use super::{index, index_word, narrow, nearest, octet, real, truncated, unsigned, whole, wide, word, wrapped_index};

    #[test]
    fn indexes_wrap_at_256() {
        assert_eq!([0.0, 7.25, 255.5, 256.0, 1000.25, -0.25, -1.0, -256.0, -300.25].map(wrapped_index), [0.0, 7.25, 255.5, 0.0, 232.25, 255.75, 255.0, 0.0, 211.75]);
        assert_eq!([1e10, -1e10].map(wrapped_index), [12_147_483_648.0, -7_852_516_352.0]);
    }

    #[test]
    fn doubles_become_the_nearest_singles() {
        // 1 と次の単精度の数の中央は偶数へ、中央を超えれば上へ。最も大きい単精度の数の隣の中央からは無限大。
        let step = f64::from(f32::EPSILON);
        assert_eq!([1.0 + step / 2.0, 1.0 + step * 1.5, 1.0 + step * 0.501].map(narrow), [1.0, 1.0 + 2.0 * f32::EPSILON, 1.0 + f32::EPSILON]);
        assert_eq!([3.402_823_5e38, 3.402_823_6e38, -1e300, f64::INFINITY].map(narrow), [f32::MAX, f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY]);
        assert_eq!([1e-45, 7e-46, -1e-300, -0.0, 1.0e-40].map(|value| narrow(value).to_bits()), [1, 0, 0x8000_0000, 0x8000_0000, 1e-40f32.to_bits()]);
        assert!(narrow(f64::NAN).is_nan());
    }

    #[test]
    fn singles_become_integers_as_measured() {
        assert_eq!([1.9, -1.9, f32::NAN, 3e9, -2_147_483_648.0, 16_777_217.0, 2_147_483_520.0, 0.9].map(truncated), [1, -1, i32::MIN, i32::MIN, i32::MIN, 16_777_216, 2_147_483_520, 0]);
        assert_eq!([2.5, -2.5, 0.49, 1e20].map(nearest), [3, -3, 0, i32::MIN]);
    }

    #[test]
    fn wide_integers_stop_at_the_largest() {
        assert_eq!([7, 1 << 31, 1 << 32, u64::MAX].map(word), [7, 1 << 31, u32::MAX, u32::MAX]);
        assert_eq!([0, 255, 256, u32::MAX].map(octet), [0, 255, 255, 255]);
        assert_eq!([0, 70000].map(index), [0, 70000]);
    }

    #[test]
    fn doubles_become_wide_integers() {
        assert_eq!([0.999, 1.5, 4_294_967_296.0, 9_007_199_254_740_993.0, 36_028_797_018_963_968.0, -3.0, f64::NAN, 1e300].map(wide), [0, 1, 1 << 32, 9_007_199_254_740_992, 1 << 55, 0, 0, u64::MAX]);
        assert_eq!([255.9, 4_294_964_992.0, 4_294_967_296.0, -1.0].map(unsigned), [255, 4_294_964_992, u32::MAX, 0]);
        assert_eq!([7.9, -1.9, 2_147_483_647.5, 2_147_483_648.0, -2_147_483_648.0, f64::NAN].map(index_word), [7, u32::MAX, 0x7fff_ffff, 0x8000_0000, 0x8000_0000, 0x8000_0000]);
    }

    #[test]
    fn signed_integers_go_both_ways() {
        assert_eq!([2.9, -2.9, -0.0, f64::NAN, 1e300, -1e300].map(whole), [2, -2, 0, 0, i64::MAX, -i64::MAX]);
        assert_eq!([5, -5, 1 << 40, -(1 << 40) - 1].map(real), [5.0, -5.0, 1_099_511_627_776.0, -1_099_511_627_777.0]);
    }
}
