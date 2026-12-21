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
/// - 後: `value` と同じ数値の `usize` (この crate の動くホストでは `usize` は 32 ビット以上) @test(widening_conversions_preserve_values)
#[must_use]
///
/// 篩型で絞らない: 値を保つ変換だが実装はバイトごとのビットの並べ替え (値は篩型に載らない)
#[flux_rs::spec(fn(u32) -> usize)]
pub fn usize_from_u32(value: u32) -> usize {
    value.to_le_bytes().into_iter().enumerate().fold(0usize, |bits, (at, byte)| bits | (usize::from(byte) << at.wrapping_mul(8)))
}

/// 32 ビットの値を 64 ビットへ 0 拡張する (`u64::from` は const fn で使えない)。
///
/// # 契約
/// - 後: `value` と同じ数値の `u64` @test(widening_conversions_preserve_values)
#[must_use]
///
/// 篩型で絞らない: 値を保つ変換だが実装はバイトごとのビットの並べ替え (値は篩型に載らない)
#[flux_rs::spec(fn(u32) -> u64)]
pub const fn u64_from_u32(value: u32) -> u64 {
    let bytes = value.to_le_bytes();
    u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], 0, 0, 0, 0])
}

/// ホストの `usize` の長さや位置を 64 ビットへ 0 拡張する。
///
/// # 契約
/// - 後: `value` と同じ数値の `u64` (この crate の動くホストでは `usize` は 64 ビット以下) @test(widening_conversions_preserve_values)
#[must_use]
///
/// 篩型で絞らない: 値を保つ変換だが実装はバイトごとのビットの並べ替え (値は篩型に載らない)
#[flux_rs::spec(fn(usize) -> u64)]
pub fn u64_from_usize(value: usize) -> u64 {
    value.to_le_bytes().into_iter().enumerate().fold(0u64, |bits, (at, byte)| bits | (u64::from(byte) << at.wrapping_mul(8)))
}

/// ホストの `isize` の値を 64 ビットの符号つき整数へ符号拡張する。
///
/// # 契約
/// - 後: `value` と同じ数値の `i64` (この crate の動くホストでは `isize` は 64 ビット以下) @test(widening_conversions_preserve_values)
#[must_use]
///
/// 篩型で絞らない: 値を保つ変換だが実装はバイトごとのビットの並べ替え (値は篩型に載らない)
#[flux_rs::spec(fn(isize) -> i64)]
pub fn i64_from_isize(value: isize) -> i64 {
    if value < 0 { 0i64.wrapping_sub_unsigned(u64_from_usize(value.unsigned_abs())) } else { u64_from_usize(value.cast_unsigned()).cast_signed() }
}

/// 32 ビットの下位 8 ビット。
///
/// # 契約
/// - 後: `value` の下位 8 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u32) -> u8)]
pub const fn low_u8(value: u32) -> u8 {
    value.to_le_bytes()[0]
}

/// 32 ビットの下位 16 ビット。
///
/// # 契約
/// - 後: `value` の下位 16 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u32) -> u16)]
pub const fn low_u16(value: u32) -> u16 {
    let bytes = value.to_le_bytes();
    u16::from_le_bytes([bytes[0], bytes[1]])
}

/// 64 ビットの下位 32 ビット。
///
/// # 契約
/// - 後: `value` の下位 32 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> u32)]
pub const fn low_u32(value: u64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 128 ビットの下位 64 ビット。
///
/// # 契約
/// - 後: `value` の下位 64 ビット @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u128) -> u64)]
pub const fn low_u64(value: u128) -> u64 {
    let bytes = value.to_le_bytes();
    u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])
}

/// 64 ビットの符号つき整数の下位 16 ビット (2 の補数)。
///
/// # 契約
/// - 後: `value` の下位 16 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> i16)]
pub const fn low_i16(value: i64) -> i16 {
    let bytes = value.to_le_bytes();
    i16::from_le_bytes([bytes[0], bytes[1]])
}

/// 64 ビットの符号つき整数の下位 32 ビット (2 の補数)。
///
/// # 契約
/// - 後: `value` の下位 32 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> i32)]
pub const fn low_i32(value: i64) -> i32 {
    let bytes = value.to_le_bytes();
    i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 128 ビットの符号つき整数の下位 64 ビット (2 の補数)。
///
/// # 契約
/// - 後: `value` の下位 64 ビットを符号つき整数として読んだ値 @test(low_conversions_take_least_significant_bytes)
#[must_use]
///
/// 篩型で絞らない: 切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i128) -> i64)]
pub const fn low_i64(value: i128) -> i64 {
    let bytes = value.to_le_bytes();
    i64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]])
}

/// 64 ビットの値を `u16` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が `u16::MAX` を越えれば `u16::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> u16)]
pub const fn saturating_u16_from_u64(value: u64) -> u16 {
    if value > 0xFFFF { u16::MAX } else { low_u16(low_u32(value)) }
}

/// 64 ビットの値を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が `u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> u32)]
pub const fn saturating_u32_from_u64(value: u64) -> u32 {
    if value > 0xFFFF_FFFF { u32::MAX } else { low_u32(value) }
}

/// `usize` の値を `u32` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が `u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(usize) -> u32)]
pub fn saturating_u32_from_usize(value: usize) -> u32 {
    saturating_u32_from_u64(u64_from_usize(value))
}

/// 64 ビットの値をホストの `usize` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が `usize::MAX` を越えれば `usize::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> usize)]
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
/// - 後: `value` が負なら 0、`usize::MAX` を越えれば `usize::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i128) -> usize)]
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
/// - 後: `value` が `u64::MAX` を越えれば `u64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u128) -> u64)]
pub const fn saturating_u64_from_u128(value: u128) -> u64 {
    if value > 0xFFFF_FFFF_FFFF_FFFF { u64::MAX } else { low_u64(value) }
}

/// 64 ビットの符号つき整数を `i16` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が小さすぎれば `i16::MIN`、大きすぎれば `i16::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> i16)]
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
/// - 後: `value` が負なら 0、`u8::MAX` を越えれば `u8::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i16) -> u8)]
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
/// - 後: `value` が負なら 0、`u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> u32)]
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
/// - 後: `value` が負なら 0、`u32::MAX` を越えれば `u32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i128) -> u32)]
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
/// - 後: `value` が `i32::MAX` を越えれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(usize) -> i32)]
pub fn saturating_i32_from_usize(value: usize) -> i32 {
    if u64_from_usize(value) > 0x7FFF_FFFF { i32::MAX } else { low_i32(u64_from_usize(value).cast_signed()) }
}

/// 64 ビットの符号なし整数を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が `i32::MAX` を越えれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> i32)]
pub const fn saturating_i32_from_u64(value: u64) -> i32 {
    if value > 0x7FFF_FFFF { i32::MAX } else { low_i32(value.cast_signed()) }
}

/// 64 ビットの符号つき整数を `i32` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が小さすぎれば `i32::MIN`、大きすぎれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> i32)]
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
/// - 後: `value` が小さすぎれば `i32::MIN`、大きすぎれば `i32::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i128) -> i32)]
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
/// - 後: `value` が `i64::MAX` を越えれば `i64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和はビットの符号の解釈 (値は篩型に載らない)
#[flux_rs::spec(fn(u64) -> i64)]
pub const fn saturating_i64_from_u64(value: u64) -> i64 {
    if value > 0x7FFF_FFFF_FFFF_FFFF { i64::MAX } else { value.cast_signed() }
}

/// 128 ビットの符号つき整数を `i64` の範囲へ飽和させる。
///
/// # 契約
/// - 後: `value` が小さすぎれば `i64::MIN`、大きすぎれば `i64::MAX`、そうでなければ `value` @test(saturating_conversions_stop_at_named_bounds)
#[must_use]
///
/// 篩型で絞らない: 飽和の切り詰めはビットの並びの切り出し (値は篩型に載らない)
#[flux_rs::spec(fn(i128) -> i64)]
pub const fn saturating_i64_from_i128(value: i128) -> i64 {
    if value < -0x8000_0000_0000_0000 {
        i64::MIN
    } else if value > 0x7FFF_FFFF_FFFF_FFFF {
        i64::MAX
    } else {
        low_i64(value)
    }
}

// ---------------------------------------------------------------------------
// 浮動小数点が絡む変換。Rust で浮動小数点の変換を行う方法は `as` だけだが、
// `as` は曇りなく書けないのでビット列から組み立てる。動作は言語の定義と同じ:
// 整数への変換はゼロ側への切り捨てで飽和し、f64 から f32 への絞りは最近接
// (半は偶数側) に丸め、整数から浮動小数点への変換も最近接に丸める。

/// 幅のある整数の下位 `shift` ビットを落として最近接に丸める (半は偶数側)。
///
/// # 契約
/// - 前: `shift` は 1 以上 63 以下
/// - 後: 落ちたビットが半より大きいか、半ちょうどで残る商が奇数なら切り上げた商 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 丸めはビットのずらしと覆い (値は篩型に載らない)
#[flux_rs::spec(fn(u64, u32) -> u64)]
const fn round_shr(magnitude: u64, shift: u32) -> u64 {
    let mut kept = magnitude.wrapping_shr(shift);
    let dropped = magnitude & 1u64.wrapping_shl(shift).wrapping_sub(1);
    let half = 1u64.wrapping_shl(shift.wrapping_sub(1));
    if dropped > half || (dropped == half && kept & 1 == 1) {
        kept = kept.wrapping_add(1);
    }
    kept
}

/// 64 ビットの浮動小数点をゼロ側へ切り捨てて 32 ビットの整数にする (範囲外は飽和)。
/// x86 の cvttsd2si とは違い、正の範囲外は i32::MAX になる (indefinite ではない)。
///
/// # 契約
/// - 後: `value` の整数部。範囲外なら最も近い端、NaN なら 0 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 浮動小数点のビット列からの組み立て (値は篩型に載らない)
#[flux_rs::spec(fn(f64) -> i32)]
pub const fn trunc_i32_from_f64(value: f64) -> i32 {
    // 64 ビットの切り捨ては全ての範囲で正確か飽和なので、そこからの飽和の絞りは
    // 直接の変換と同じ答えになる (32 ビットの範囲内では正確、外では両方とも端に張り付く)
    saturating_i32_from_i64(trunc_i64_from_f64(value))
}

/// 64 ビットの浮動小数点をゼロ側へ切り捨てて 64 ビットの整数にする (範囲外は飽和)。
///
/// # 契約
/// - 後: `value` の整数部。範囲外なら最も近い端、NaN なら 0 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 浮動小数点のビット列からの組み立て (値は篩型に載らない)
#[flux_rs::spec(fn(f64) -> i64)]
pub const fn trunc_i64_from_f64(value: f64) -> i64 {
    if value.is_nan() {
        return 0;
    }
    let bits = value.to_bits();
    let negative = bits & 0x8000_0000_0000_0000 != 0;
    let exponent = bits.wrapping_shr(52) & 0x7ff;
    if exponent < 1023 {
        return 0;
    }
    let power = low_u32(exponent.wrapping_sub(1023));
    if power > 63 {
        return if negative { i64::MIN } else { i64::MAX };
    }
    let mantissa = (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000;
    // power は 63 以下 — 53 ビットの仮数を最大 11 左にずらしても 64 ビットに収まる
    let magnitude = if power <= 52 {
        mantissa.wrapping_shr(52u32.wrapping_sub(power))
    } else {
        mantissa.wrapping_shl(power.wrapping_sub(52))
    };
    if magnitude >= 0x8000_0000_0000_0000 {
        return if negative { i64::MIN } else { i64::MAX };
    }
    let small = magnitude.cast_signed();
    if negative { small.wrapping_neg() } else { small }
}

/// 64 ビットの浮動小数点を 32 ビットの浮動小数点へ絞る (最近接・半は偶数側)。
///
/// # 契約
/// - 後: `value` に最も近い f32。絶対値が大きすぎれば無限大 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 浮動小数点のビット列からの組み立て (値は篩型に載らない)
#[flux_rs::spec(fn(f64) -> f32)]
pub const fn f32_from_f64(value: f64) -> f32 {
    let bits = value.to_bits();
    let sign = if bits & 0x8000_0000_0000_0000 != 0 { 0x8000_0000u32 } else { 0 };
    let exponent = bits.wrapping_shr(52) & 0x7ff;
    let fraction = bits & 0x000f_ffff_ffff_ffff;
    if exponent == 0x7ff {
        if fraction == 0 {
            return f32::from_bits(sign | 0x7f80_0000);
        }
        // NaN — 静かなビットを立て、仮数の上位を写す (0 にならないように)
        let payload = low_u32(fraction.wrapping_shr(29)) & 0x003f_ffff;
        return f32::from_bits(sign | 0x7fc0_0000 | payload);
    }
    if exponent == 0 {
        // f64 の非正規は f32 の最小の非正規の半分よりずっと小さい — ±0 に丸まる
        return f32::from_bits(sign);
    }
    // 整数部の指数 (倍精度のバイアスつき) — 単精度のバイアスでは exponent - 896
    if exponent >= 1151 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    let significand = fraction | 0x0010_0000_0000_0000;
    if exponent >= 897 {
        // 正規の出力 — 仮数を 29 ビット落として最近接に丸める
        let mut kept = round_shr(significand, 29);
        let mut out_exponent = low_u32(exponent.wrapping_sub(896));
        if kept == 0x0100_0000 {
            kept = 0x0080_0000;
            out_exponent = out_exponent.wrapping_add(1);
            if out_exponent == 255 {
                return f32::from_bits(sign | 0x7f80_0000);
            }
        }
        return f32::from_bits(sign | out_exponent.wrapping_shl(23) | (low_u32(kept) & 0x007f_ffff));
    }
    // 非正規の出力 — 2^-150 以下は 0 (半は偶数側で 0) に丸まる
    if exponent < 874 {
        return f32::from_bits(sign);
    }
    // シフトは 926 - exponent で 30 から 52 — 落ちるビットは全て u64 に残る
    let shift = low_u32(926u64.wrapping_sub(exponent));
    let kept = round_shr(significand, shift);
    // 丸めで 2^23 に達すれば最小の正規のビット列になる (指数 0 の並びと一致する)
    f32::from_bits(sign | low_u32(kept))
}

/// 64 ビットの整数を倍精度の浮動小数点にする (最近接 — 2^53 より大きいと丸まる)。
///
/// # 契約
/// - 後: `value` に最も近い f64 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 浮動小数点のビット列への組み立て (値は篩型に載らない)
#[flux_rs::spec(fn(i64) -> f64)]
pub const fn f64_from_i64(value: i64) -> f64 {
    if value == 0 {
        return 0.0;
    }
    let negative = value < 0;
    let magnitude = value.unsigned_abs();
    let top = 63u32.wrapping_sub(magnitude.leading_zeros());
    let mut exponent_field = 1023u64.wrapping_add(u64_from_u32(top));
    let mut kept = if top <= 52 {
        magnitude.wrapping_shl(52u32.wrapping_sub(top))
    } else {
        round_shr(magnitude, top.wrapping_sub(52))
    };
    if kept == 0x0020_0000_0000_0000 {
        kept = 0x0010_0000_0000_0000;
        exponent_field = exponent_field.wrapping_add(1);
    }
    let sign = if negative { 0x8000_0000_0000_0000u64 } else { 0 };
    f64::from_bits(sign | exponent_field.wrapping_shl(52) | (kept & 0x000f_ffff_ffff_ffff))
}

/// 32 ビットの整数を単精度の浮動小数点にする (最近接 — 2^24 より大きいと丸まる)。
///
/// # 契約
/// - 後: `value` に最も近い f32 @test(float_conversions_are_defined)
#[must_use]
///
/// 篩型で絞らない: 浮動小数点のビット列への組み立て (値は篩型に載らない)
#[flux_rs::spec(fn(i32) -> f32)]
pub const fn f32_from_i32(value: i32) -> f32 {
    if value == 0 {
        return 0.0;
    }
    let negative = value < 0;
    let magnitude = value.unsigned_abs();
    let top = 31u32.wrapping_sub(magnitude.leading_zeros());
    let mut exponent_field = 127u32.wrapping_add(top);
    let mut kept = if top <= 23 {
        magnitude.wrapping_shl(23u32.wrapping_sub(top))
    } else {
        low_u32(round_shr(u64_from_u32(magnitude), top.wrapping_sub(23)))
    };
    if kept == 0x0100_0000 {
        kept = 0x0080_0000;
        exponent_field = exponent_field.wrapping_add(1);
    }
    let sign = if negative { 0x8000_0000u32 } else { 0 };
    f32::from_bits(sign | exponent_field.wrapping_shl(23) | (kept & 0x007f_ffff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widening_conversions_preserve_values() {
        assert_eq!(usize_from_u32(0x89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(u64_from_usize(0x89AB_CDEF), 0x89AB_CDEF);
        assert_eq!(u64_from_u32(0x89AB_CDEF), 0x89AB_CDEF);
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

    #[test]
    fn float_conversions_are_defined() {
        assert_eq!(trunc_i32_from_f64(3.7), 3);
        assert_eq!(trunc_i32_from_f64(-3.7), -3);
        assert_eq!(trunc_i32_from_f64(3e9), i32::MAX);
        assert_eq!(trunc_i32_from_f64(-3e9), i32::MIN);
        assert_eq!(trunc_i32_from_f64(f64::NAN), 0);
        assert_eq!(trunc_i64_from_f64(3.7), 3);
        assert_eq!(trunc_i64_from_f64(1e19), i64::MAX);
        assert_eq!(f32_from_f64(1.5), 1.5);
        assert_eq!(f32_from_f64(1e300), f32::INFINITY);
        assert_eq!(f64_from_i64(0), 0.0);
        assert_eq!(f64_from_i64(4_000_000_000), 4e9);
        assert_eq!(f32_from_i32(16_777_216), 16_777_216.0);
        // 縁: 整数への切り捨て
        assert_eq!(trunc_i32_from_f64(0.999), 0);
        assert_eq!(trunc_i32_from_f64(-0.999), 0);
        assert_eq!(trunc_i32_from_f64(2_147_483_647.0), i32::MAX);
        assert_eq!(trunc_i32_from_f64(2_147_483_648.0), i32::MAX);
        assert_eq!(trunc_i32_from_f64(-2_147_483_648.0), i32::MIN);
        assert_eq!(trunc_i32_from_f64(-2_147_483_649.0), i32::MIN);
        assert_eq!(trunc_i32_from_f64(f64::INFINITY), i32::MAX);
        assert_eq!(trunc_i32_from_f64(f64::NEG_INFINITY), i32::MIN);
        assert_eq!(trunc_i64_from_f64(-9_223_372_036_854_775_808.0), i64::MIN);
        assert_eq!(trunc_i64_from_f64(9_223_372_036_854_775_808.0), i64::MAX, "2^63 は正で飽和");
        assert_eq!(trunc_i64_from_f64(4_611_686_018_427_387_904.0), 4_611_686_018_427_387_904, "2^62 は正確");
        assert_eq!(trunc_i64_from_f64(f64::NAN), 0);
        // 縁: f32 への絞り — 丸め・非正規・桁上がり
        assert_eq!(f32_from_f64(0.0), 0.0);
        assert_eq!(f32_from_f64(-0.0), -0.0);
        assert_eq!(f32_from_f64(-1.5), -1.5);
        // 半の偶数側: 1+2^-24 は 1.0 と 1+2^-23 の丁度半分 — 偶数の 1.0 に丸まる。
        // 半分より少し大きい 1+1.5×2^-24 は 1+2^-23 に丸まる。
        assert_eq!(f32_from_f64(1.0 + 2f64.powi(-24)), 1.0, "半は偶数側の 1.0");
        assert_eq!(f32_from_f64(1.0 + 1.5 * 2f64.powi(-24)), f32::from_bits(0x3f80_0001), "半より大きい");
        assert_eq!(f32_from_f64(1.0), 1.0);
        // 最小の正規の f32 より小さいものは非正規に — 2^-130 は 2^-130 に最も近い非正規
        assert_eq!(f32_from_f64(2f64.powi(-130)), f32::from_bits(0x0008_0000), "2^-130 は M=2^19 の非正規");
        // 最小の非正規の半分は偶数側の 0 に、少し大きければ最小の非正規に
        assert_eq!(f32_from_f64(2f64.powi(-150)), f32::from_bits(0), "半は偶数の 0");
        assert_eq!(f32_from_f64(3.0 * 2f64.powi(-150)), f32::from_bits(2), "量子の 2 個分");
        // 丸めの桁上がりで正規の最小になる
        assert_eq!(f32_from_f64((2.0 - 2f64.powi(-24)) * 2f64.powi(-127)), f32::from_bits(0x0080_0000), "非正規から正規への桁上がり");
        // 大きい側の桁上がりは無限大に
        assert_eq!(f32_from_f64((2.0 - 2f64.powi(-24)) * 2f64.powi(127)), f32::INFINITY, "正規の天井の丸め");
        assert_eq!(f32_from_f64(f64::NEG_INFINITY), f32::NEG_INFINITY);
        assert!(f32_from_f64(f64::NAN).is_nan());
        // 縁: 整数から浮動小数点 — 最近接の丸め
        assert_eq!(f64_from_i64(1), 1.0);
        assert_eq!(f64_from_i64(-1), -1.0);
        assert_eq!(f64_from_i64(i64::MAX), 9_223_372_036_854_775_808.0, "2^63 に丸まる");
        assert_eq!(f64_from_i64(i64::MIN), -9_223_372_036_854_775_808.0);
        assert_eq!(f64_from_i64((1i64 << 53) + 1), f64::from_bits(0x4340_0000_0000_0000), "半は偶数側の 2^53");
        assert_eq!(f32_from_i32((1 << 24) + 1), f32::from_bits(0x4b80_0000), "半は偶数側の 2^24");
        assert_eq!(f32_from_i32(-16_777_216), -16_777_216.0);
        assert_eq!(f32_from_i32(i32::MAX), 2_147_483_648.0, "2^31 に丸まる");
    }
}
