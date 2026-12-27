//! RCPSS・RCPPS と RSQRTSS・RSQRTPS の近似 (Intel の実 CPU の値)。
//!
//! 近似の値は IEEE が決めず CPU の実装ごとに違う。sake は Intel の CPU の値を使う: 結果の仮数の上位 12 ビットは
//! 入力の仮数の上位 11 ビット (RSQRT は指数の偶奇と上位 10 ビット) だけで決まり、下位 11 ビットは 0。表は試験を
//! 動かす Intel の CPU から取り、checks/x86-oracle が Intel の CPU の上で全ての入力の形で同じ値になることを確かめる (他の作り手の CPU では
//! Intel の SDM の相対誤差 1.5 × 2^-12 の範囲で比べる)。表がその範囲に入ることは tests/ieee.rs が全ての仮数で確かめる。例外は起こさず、
//! MXCSR の丸め・FTZ・DAZ によらない。非正規化数の入力は 0 として扱い、非正規化数になる結果は 0 にする。

use sake_num::{Absent, Clamped, OrAbsent as _};

/// 単精度の符号。
mod tables;
use self::tables::{RECIPROCAL, ROOT_EVEN, ROOT_ODD};

const SIGN: u32 = 0x8000_0000;
/// 単精度の無限大。
const INFINITY: u32 = 0x7F80_0000;
/// 単精度の不定値 (負の静かな NaN)。
const INDEFINITE: u32 = 0xFFC0_0000;
/// 静かな NaN の印。
const QUIET: u32 = 0x0040_0000;

/// 逆数の近似 (RCPSS)。
///
/// # 契約
/// - 後: NaN は静かにした値、±0 と非正規化数は ±∞、±∞ は ±0、他は Intel の CPU の近似 (非正規化数になる結果は ±0、相対誤差 1.5 × 2^-12 以下) @test(sse_instructions_match_the_cpu) @test(approximations_stay_within_the_documented_error)
#[must_use]
pub fn reciprocal(bits: u32) -> u32 {
    let sign = bits & SIGN;
    let field = (bits >> 23) & 0xFF;
    let mantissa = bits & 0x7F_FFFF;
    match field {
        0xFF if mantissa != 0 => bits | QUIET,
        0xFF => sign,
        0 => sign | INFINITY,
        _ => {
            // 入力 2^(field - 127) × 1.m の逆数は 2^(127 - field) × (表の値、指数 126)。
            let result = 253u32.wrapping_sub(field);
            if field >= 253 {
                return sign;
            }
            let entry = RECIPROCAL.get(usize::clamped(mantissa >> 12)).copied().absent(Absent::PastEnd, 0);
            sign | (result << 23) | (u32::from(entry) << 11)
        }
    }
}

/// 平方根の逆数の近似 (RSQRTSS)。
///
/// # 契約
/// - 後: NaN は静かにした値、±0 と非正規化数は ±∞、+∞ は +0、負の値は不定値、他は Intel の CPU の近似 (相対誤差 1.5 × 2^-12 以下) @test(sse_instructions_match_the_cpu) @test(approximations_stay_within_the_documented_error)
#[must_use]
pub fn reciprocal_root(bits: u32) -> u32 {
    let sign = bits & SIGN;
    let field = (bits >> 23) & 0xFF;
    let mantissa = bits & 0x7F_FFFF;
    match field {
        0xFF if mantissa != 0 => bits | QUIET,
        0 => sign | INFINITY,
        _ if sign != 0 => INDEFINITE,
        0xFF => 0,
        _ => {
            // 入力 2^E × 1.m (E = field - 127) の平方根の逆数は 2^(-floor(E / 2)) × (表の値、指数 126)。表は E の偶奇で選ぶ。
            let unbiased = i32::clamped(field).wrapping_sub(127);
            // floor(E / 2) は div_euclid (負の奇数も下へ丸める)。
            let table = if unbiased & 1 == 0 { &ROOT_EVEN } else { &ROOT_ODD };
            let half = unbiased.div_euclid(2);
            let result = u32::clamped(126i32.wrapping_sub(half));
            let entry = table.get(usize::clamped(mantissa >> 13)).copied().absent(Absent::PastEnd, 0);
            (result << 23) | (u32::from(entry) << 11)
        }
    }
}
