//! x87 が単精度の精度で 0 の方向へ丸めて計算するときの四則 (kikizake の D3DX9.LOAD.DXTENC)。最も近い値へ丸める方は単精度の
//! 演算そのもの。
//!
//! 倍精度で求めた値とその誤りの向きから 0 に近い側の単精度の値を選ぶ (答えは [`sake_float`] の x87 と同じ)。

use sake_raster::single::narrow;

pub(super) fn add(a: f32, b: f32) -> f32 {
    let (a, b) = (f64::from(a), f64::from(b));
    let sum = a + b;
    let back = sum - a;
    chopped(sum, (a - (sum - back)) + (b - back))
}

pub(super) fn sub(a: f32, b: f32) -> f32 {
    add(a, -b)
}

// 単精度の積は倍精度でちょうど。
pub(super) fn mul(a: f32, b: f32) -> f32 {
    chopped(f64::from(a) * f64::from(b), 0.0)
}

pub(super) fn div(a: f32, b: f32) -> f32 {
    let (a, b) = (f64::from(a), f64::from(b));
    let quotient = a / b;
    let rest = (-quotient).mul_add(b, a);
    chopped(quotient, rest / b)
}

/// 正確な値 `high` + `low` (`low` は `high` の丸めの誤り) を単精度へ切り捨てた値。
fn chopped(high: f64, low: f64) -> f32 {
    let near = narrow(high);
    if !high.is_finite() {
        return near;
    }
    let wide = f64::from(near);
    let below = low != 0.0 && low.is_sign_negative() != high.is_sign_negative();
    if wide.abs() > high.abs() || (wide == high && below && wide != 0.0) {
        f32::from_bits(near.to_bits().wrapping_sub(1))
    } else {
        near
    }
}
