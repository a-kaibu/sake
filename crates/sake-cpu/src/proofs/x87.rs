//! x87 の値と状態の証明。

use crate::alu::{self, Bcd, DivideError, Shift};
use crate::decode::parts;
use crate::inst::AddrSize;
use crate::segmented::{Reach, Rights, Segment, Touch};
use crate::state::{Flags, Width};

pub(super) fn any_f80() -> crate::f80::F80 {
    crate::f80::F80 { significand: kani::any(), sign_exponent: kani::any() }
}

pub(super) fn any_rounding() -> crate::f80::Rounding {
    crate::f80::Rounding::from_control(kani::any())
}

/// 範囲: 全ての 80 ビットの値の組、全ての精度と丸めの方向。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn f80_add_never_panics() {
    let precision = crate::f80::Precision::from_control(kani::any());
    let _ = any_f80().add(any_f80(), precision, any_rounding());
}

/// 範囲: 全ての 80 ビットの値の組、全ての精度と丸めの方向。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn f80_mul_never_panics() {
    let precision = crate::f80::Precision::from_control(kani::any());
    let _ = any_f80().mul(any_f80(), precision, any_rounding());
}

/// u128 の割り算の代わり: 任意の (商、余り)。どんな値でも止まらないなら、本物の値でも止まらない。
pub(super) fn any_division(_dividend: u128, _divisor: u128) -> (u128, u128) {
    (kani::any(), kani::any())
}

/// isqrt の代わり: 任意の根。
pub(super) fn any_root(_n: u128) -> u128 {
    kani::any()
}

/// 範囲: 全ての 80 ビットの値の組、全ての精度と丸めの方向。128 ビットの割り算は任意の (商、余り) に置き換える (値は TestFloat の比較)。
#[kani::proof]
#[kani::unwind(1)]
#[kani::stub(crate::f80::wide_divide, any_division)]
pub(super) fn f80_div_never_panics() {
    let precision = crate::f80::Precision::from_control(kani::any());
    let _ = any_f80().div(any_f80(), precision, any_rounding());
}

/// 範囲: 全ての 80 ビットの値、全ての精度と丸めの方向。整数の平方根は任意の値に置き換える (値は TestFloat の比較と isqrt_is_the_floor_root)。
#[kani::proof]
#[kani::unwind(1)]
#[kani::stub(crate::f80::isqrt, any_root)]
pub(super) fn f80_sqrt_never_panics() {
    let precision = crate::f80::Precision::from_control(kani::any());
    let _ = any_f80().sqrt(precision, any_rounding());
}

/// 範囲: 全ての 80 ビットの値と方向での整数への丸め・比較・単精度と倍精度への丸め・全ての幅の整数への丸め、全ての f32・f64・i64 から。
#[kani::proof]
#[kani::unwind(4)]
pub(super) fn f80_conversions_never_panic() {
    let value = any_f80();
    let rounding = any_rounding();
    let _ = value.round_int(rounding);
    let _ = value.compare(any_f80(), kani::any());
    let _ = value.to_f32_bits(rounding);
    let _ = value.to_f64_bits(rounding);
    for integer in [crate::f80::Integer::I16, crate::f80::Integer::I32, crate::f80::Integer::I64] {
        let _ = value.to_int(integer, rounding);
    }
    let _ = crate::f80::F80::from_f32_bits(kani::any());
    let _ = crate::f80::F80::from_f64_bits(kani::any());
    let _ = crate::f80::F80::from_i64(kani::any());
}

/// x87 の状態語とタグ語の読み書き、積む・下ろすが、FLDENV・FNSTENV と同じ形を保つ。
#[kani::proof]
#[kani::unwind(9)]
pub(super) fn fpu_words_round_trip() {
    let mut fpu = crate::fpu::Fpu::with_control(kani::any());
    let (status, tags): (u16, u16) = (kani::any(), kani::any());
    fpu.set_status(status);
    fpu.set_tags(tags);
    // 状態語: 例外・SF・条件の符号・TOP は書いた値のまま、ES と B は隠していない例外から決まる。
    let read = fpu.status();
    let kept = 0x3F | 0x40 | 0x4700 | 0x3800;
    assert_eq!(read & kept, status & kept);
    let pending = status & !fpu.control() & 0x3F != 0;
    assert_eq!(read & 0x8080 == 0x8080, pending);
    assert_eq!(read & 0x8080 == 0, !pending);
    // タグ語: 空き (3) かどうかは書いた値のまま。空きでない欄は中身から決まる (3 にならない)。
    let words = fpu.tags();
    for at in 0..8u32 {
        assert_eq!(words.wrapping_shr(at * 2) & 3 == 3, tags.wrapping_shr(at * 2) & 3 == 3);
    }
    // 積んで下ろすと TOP と空きが戻る。
    let (top, before) = (fpu.top(), fpu.tags() & 0xFFFF);
    let room = fpu.room();
    fpu.push(any_f80());
    assert_eq!(fpu.top(), top.wrapping_add(7) & 7);
    assert!(fpu.st(0).is_some());
    fpu.pop();
    assert_eq!(fpu.top(), top);
    if room {
        assert_eq!(fpu.tags(), before);
    }
}

/// FSCALE が任意の 80 ビットの値の組と方向で止まらず、±0 でずらせば有限の値はそのまま。
#[kani::proof]
#[kani::unwind(1)]
pub(super) fn f80_scale_never_panics() {
    let (value, by) = (any_f80(), any_f80());
    let rounding = any_rounding();
    let scaled = value.scale(by, rounding);
    if by.class() == crate::f80::Class::Zero && value.class() == crate::f80::Class::Normal {
        assert_eq!(scaled.value, value);
    }
}
