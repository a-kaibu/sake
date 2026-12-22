//! 数の変え方の Kani の証明: 処理系の変換と全てのビット列で同じ。

use super::{index_word, narrow, truncated, wide};

#[kani::proof]
#[kani::unwind(1)]
fn gl_narrow() {
    let value = f64::from_bits(kani::any());
    let (made, host) = (narrow(value), value as f32);
    assert!(made.to_bits() == host.to_bits() || (made.is_nan() && host.is_nan()));
}

#[kani::proof]
#[kani::unwind(1)]
fn gl_truncated() {
    let value = f32::from_bits(kani::any());
    let inside = value >= -2_147_483_648.0 && value < 2_147_483_648.0;
    assert!(truncated(value) == if inside { value as i32 } else { i32::MIN });
}

#[kani::proof]
#[kani::unwind(1)]
fn gl_wide() {
    let value = f64::from_bits(kani::any());
    assert!(wide(value) == value as u64);
}

#[kani::proof]
#[kani::unwind(1)]
fn gl_index_word() {
    let value = f64::from_bits(kani::any());
    let inside = value > -2_147_483_648.0 && value < 2_147_483_648.0;
    assert!(index_word(value) == if inside { (value as i32).cast_unsigned() } else { 0x8000_0000 });
}
