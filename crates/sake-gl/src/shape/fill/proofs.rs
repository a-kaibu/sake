//! 三角形の行の範囲の Kani の証明。

use super::{fixed, held, low};
use crate::format::Depth;

/// 描く範囲は、整数の範囲と面の範囲の両方に入る番号だけ。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_held() {
    let (first, end, left, right, at): (i64, i64, u32, u32, u32) = kani::any();
    kani::assume(left <= right);
    let both = first <= i64::from(at) && i64::from(at) < end && left <= at && at < right;
    assert!(held(first, end, left, right).contains(&at) == both);
}

/// 固定小数点の奥行きは、範囲の中では処理系の変換と同じで、下位の語は値の下の 32 ビット。
#[kani::proof]
#[kani::unwind(1)]
fn gl_shape_fixed() {
    let (value, whole): (f32, i64) = kani::any();
    assert!(low(whole) == whole as u32);
    kani::assume(value > -1.0 && value < 1.0);
    assert!(fixed(value, Depth::Bits32) == (f64::from(value) * 2_147_483_648.0) as i32 as u32);
}
