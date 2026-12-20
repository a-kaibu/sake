//! 整数の幅を変える、失敗の無い変換。
//!
//! `TryFrom::try_from` は値の範囲まで型に出ないので、既に範囲が分かっている値でも失敗しうる形になる。
//! ここにあるのは、切り詰めること・飽和させること・ホストの `usize` の幅の仮定を名前にした変換である。

/// `usize` は少なくとも 32 ビット (u32 のアドレスや長さをそのまま入れられる)。
const _: () = assert!(usize::BITS >= u32::BITS);
/// `usize` は u64 に収まる (sake の動くホストは 32 ビットか 64 ビット)。
const _: () = assert!(usize::BITS <= u64::BITS);

/// 32 ビットの長さやアドレスをホストの `usize` へ 0 拡張する。
///
/// # 契約
/// - 前: なし
/// - 後: `value` と同じ数値の `usize` (この crate の動くホストでは `usize` は 32 ビット以上) @test(widening_conversions_preserve_values)
#[must_use]
pub fn usize_from_u32(value: u32) -> usize {
    value.to_le_bytes().into_iter().enumerate().fold(0usize, |bits, (at, byte)| bits | (usize::from(byte) << at.wrapping_mul(8)))
}

/// ホストの `usize` の長さや位置を 64 ビットへ 0 拡張する。
///
/// # 契約
/// - 前: なし
/// - 後: `value` と同じ数値の `u64` (この crate の動くホストでは `usize` は 64 ビット以下) @test(widening_conversions_preserve_values)
#[must_use]
pub fn u64_from_usize(value: usize) -> u64 {
    value.to_le_bytes().into_iter().enumerate().fold(0u64, |bits, (at, byte)| bits | (u64::from(byte) << at.wrapping_mul(8)))
}

/// ホストの `isize` の値を 64 ビットの符号つき整数へ符号拡張する。
///
/// # 契約
/// - 前: なし
/// - 後: `value` と同じ数値の `i64` (この crate の動くホストでは `isize` は 64 ビット以下) @test(widening_conversions_preserve_values)
#[must_use]
pub fn i64_from_isize(value: isize) -> i64 {
    if value < 0 { 0i64.wrapping_sub_unsigned(u64_from_usize(value.unsigned_abs())) } else { u64_from_usize(value.cast_unsigned()).cast_signed() }
}

/// 32 ビットの下位 8 ビット。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 8 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_u8(value: u32) -> u8 {
    value.to_le_bytes()[0]
}

/// 32 ビットの下位 16 ビット。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 16 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_u16(value: u32) -> u16 {
    let bytes = value.to_le_bytes();
    u16::from_le_bytes([bytes[0], bytes[1]])
}

/// 64 ビットの下位 32 ビット。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 32 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_u32(value: u64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 128 ビットの下位 64 ビット。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 64 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_u64(value: u128) -> u64 {
    let bytes = value.to_le_bytes();
    u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])
}

/// 64 ビットの符号つき整数の下位 16 ビット (2 の補数)。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 16 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_i16(value: i64) -> i16 {
    let bytes = value.to_le_bytes();
    i16::from_le_bytes([bytes[0], bytes[1]])
}

/// 64 ビットの符号つき整数の下位 32 ビット (2 の補数)。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 32 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_i32(value: i64) -> i32 {
    let bytes = value.to_le_bytes();
    i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 128 ビットの符号つき整数の下位 64 ビット (2 の補数)。
///
/// # 契約
/// - 前: なし
/// - 後: `value` の下位 64 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
pub const fn low_i64(value: i128) -> i64 {
    let bytes = value.to_le_bytes();
    i64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])
}

/// 64 ビットの値を `u16` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `u16::MAX` を越えれば `u16::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u16_from_u64(value: u64) -> u16 {
    if value > 0xFFFF { u16::MAX } else { low_u16(low_u32(value)) }
}

/// 64 ビットの値を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u32_from_u64(value: u64) -> u32 {
    if value > 0xFFFF_FFFF { u32::MAX } else { low_u32(value) }
}

/// `usize` の値を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub fn saturating_u32_from_usize(value: usize) -> u32 {
    saturating_u32_from_u64(u64_from_usize(value))
}

/// 64 ビットの値をホストの `usize` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `usize::MAX` を越えれば `usize::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub fn saturating_usize_from_u64(value: u64) -> usize {
    if value > u64_from_usize(usize::MAX) {
        return usize::MAX;
    }
    value.to_le_bytes().into_iter().enumerate().fold(0usize, |bits, (at, byte)| {
        let shift = at.wrapping_mul(8);
        if shift < usize_from_u32(usize::BITS) { bits | (usize::from(byte) << shift) } else { bits }
    })
}

/// 128 ビットの符号つき整数をホストの `usize` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が負なら 0、`usize::MAX` を越えれば `usize::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub fn saturating_usize_from_i128(value: i128) -> usize {
    if value < 0 {
        return 0;
    }
    let value = value.cast_unsigned();
    if value > u128::from(u64_from_usize(usize::MAX)) {
        return usize::MAX;
    }
    saturating_usize_from_u64(low_u64(value))
}

/// 128 ビットの値を `u64` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `u64::MAX` を越えれば `u64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u64_from_u128(value: u128) -> u64 {
    if value > 0xFFFF_FFFF_FFFF_FFFF { u64::MAX } else { low_u64(value) }
}

/// 64 ビットの符号つき整数を `i16` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が小さすぎれば `i16::MIN`、大きすぎれば `i16::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i16_from_i64(value: i64) -> i16 {
    if value < -0x8000 {
        i16::MIN
    } else if value > 0x7FFF {
        i16::MAX
    } else {
        let bytes = value.to_le_bytes();
        i16::from_le_bytes([bytes[0], bytes[1]])
    }
}

/// 16 ビットの符号つき整数を `u8` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が負なら 0、`u8::MAX` を越えれば `u8::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u8_from_i16(value: i16) -> u8 {
    if value < 0 {
        0
    } else if value > 0xFF {
        u8::MAX
    } else {
        value.cast_unsigned().to_le_bytes()[0]
    }
}

/// 64 ビットの符号つき整数を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が負なら 0、`u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u32_from_i64(value: i64) -> u32 {
    if value < 0 {
        0
    } else if value > 0xFFFF_FFFF {
        u32::MAX
    } else {
        low_u32(value.cast_unsigned())
    }
}

/// 128 ビットの符号つき整数を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が負なら 0、`u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_u32_from_i128(value: i128) -> u32 {
    if value < 0 {
        0
    } else if value > 0xFFFF_FFFF {
        u32::MAX
    } else {
        low_u32(low_u64(value.cast_unsigned()))
    }
}

/// `usize` の値を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `i32::MAX` を越えれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub fn saturating_i32_from_usize(value: usize) -> i32 {
    if u64_from_usize(value) > 0x7FFF_FFFF { i32::MAX } else { low_i32(u64_from_usize(value).cast_signed()) }
}

/// 64 ビットの符号なし整数を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `i32::MAX` を越えれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i32_from_u64(value: u64) -> i32 {
    if value > 0x7FFF_FFFF { i32::MAX } else { low_i32(value.cast_signed()) }
}

/// 64 ビットの符号つき整数を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が小さすぎれば `i32::MIN`、大きすぎれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i32_from_i64(value: i64) -> i32 {
    if value < -0x8000_0000 {
        i32::MIN
    } else if value > 0x7FFF_FFFF {
        i32::MAX
    } else {
        low_i32(value)
    }
}

/// 128 ビットの符号つき整数を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が小さすぎれば `i32::MIN`、大きすぎれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i32_from_i128(value: i128) -> i32 {
    if value < -0x8000_0000 {
        i32::MIN
    } else if value > 0x7FFF_FFFF {
        i32::MAX
    } else {
        low_i32(low_i64(value))
    }
}

/// 64 ビットの符号なし整数を `i64` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が `i64::MAX` を越えれば `i64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i64_from_u64(value: u64) -> i64 {
    if value > 0x7FFF_FFFF_FFFF_FFFF { i64::MAX } else { value.cast_signed() }
}

/// 128 ビットの符号つき整数を `i64` の範囲へ飽和させる。
///
/// # 契約
/// - 前: なし
/// - 後: `value` が小さすぎれば `i64::MIN`、大きすぎれば `i64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
pub const fn saturating_i64_from_i128(value: i128) -> i64 {
    if value < -0x8000_0000_0000_0000 {
        i64::MIN
    } else if value > 0x7FFF_FFFF_FFFF_FFFF {
        i64::MAX
    } else {
        low_i64(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widening_conversions_preserve_values() {
        assert_eq!(usize_from_u32(0x89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(u64_from_usize(0x89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(i64_from_isize(-0x1234_5678), -0x1234_5678);
        assert_eq!(i64_from_isize(0x1234_5678), 0x1234_5678);
    }

    #[test]
    fn low_conversions_take_least_significant_bytes() {
        assert_eq!(low_u8(0x1234_56AB), 0xAB);
        assert_eq!(low_u16(0x1234_56AB), 0x56AB);
        assert_eq!(low_u32(0x0123_4567_89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(low_u64(0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210), 0xFEDC_BA98_7654_3210);
        assert_eq!(low_i16(-0x1234_56AB), 0xA955u16.cast_signed());
        assert_eq!(low_i32(-0x1234_56AB), 0xEDCB_A955u32.cast_signed());
        assert_eq!(low_i64(-0x1234_5678_9ABC_DEF0i128), 0xEDCB_A987_6543_2110u64.cast_signed());
    }

    #[test]
    fn saturating_conversions_stop_at_named_bounds() {
        assert_eq!(saturating_u16_from_u64(0xFFFF), 0xFFFF);
        assert_eq!(saturating_u16_from_u64(0x1_0000), u16::MAX);
        assert_eq!(saturating_u32_from_u64(0xFFFF_FFFF), 0xFFFF_FFFF);
        assert_eq!(saturating_u32_from_u64(0x1_0000_0000), u32::MAX);
        assert_eq!(saturating_u32_from_usize(usize::MAX), u32::MAX);
        assert_eq!(saturating_usize_from_u64(u64::MAX), usize::MAX);
        assert_eq!(saturating_usize_from_i128(-1), 0);
        assert_eq!(saturating_usize_from_i128(i128::MAX), usize::MAX);
        assert_eq!(saturating_u64_from_u128(u128::MAX), u64::MAX);
        assert_eq!(saturating_i16_from_i64(i64::MIN), i16::MIN);
        assert_eq!(saturating_i16_from_i64(i64::MAX), i16::MAX);
        assert_eq!(saturating_u8_from_i16(-1), 0);
        assert_eq!(saturating_u8_from_i16(0x100), u8::MAX);
        assert_eq!(saturating_u32_from_i64(-1), 0);
        assert_eq!(saturating_u32_from_i64(i64::MAX), u32::MAX);
        assert_eq!(saturating_u32_from_i128(-1), 0);
        assert_eq!(saturating_u32_from_i128(i128::MAX), u32::MAX);
        assert_eq!(saturating_i32_from_usize(usize::MAX), i32::MAX);
        assert_eq!(saturating_i32_from_u64(u64::MAX), i32::MAX);
        assert_eq!(saturating_i32_from_u64(0x7FFF_FFFF), i32::MAX);
        assert_eq!(saturating_i32_from_i64(i64::MIN), i32::MIN);
        assert_eq!(saturating_i32_from_i64(i64::MAX), i32::MAX);
        assert_eq!(saturating_i32_from_i128(i128::MIN), i32::MIN);
        assert_eq!(saturating_i32_from_i128(i128::MAX), i32::MAX);
        assert_eq!(saturating_i64_from_u64(u64::MAX), i64::MAX);
        assert_eq!(saturating_i64_from_i128(i128::MIN), i64::MIN);
        assert_eq!(saturating_i64_from_i128(i128::MAX), i64::MAX);
    }
}
