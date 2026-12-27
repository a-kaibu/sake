//! 計算の性質。どの入力でも成り立つことを、手で作った入力でなく乱数で確かめる。

mod areas;
mod brushes;
mod pixels;
mod shapes;
mod texts;

use proptest::prelude::*;
use sake_vector::real::Real;

/// 単精度の計算で丸めの出ない小さい整数。
fn small() -> impl Strategy<Value = i32> {
    -64_i32..64
}

/// 整数 `value` の数。
fn real(value: i32) -> Real {
    Real::from_int(value)
}
