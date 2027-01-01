//! 弧の角度 (1/64 度) の三角関数。

use core::f64::consts::PI;

/// 直角と半周と一周。
pub(super) const QUADRANT: i64 = 90 * 64;
pub(super) const HALF: i64 = 180 * 64;
pub(super) const FULL: i64 = 360 * 64;

/// 角度のラジアン。
fn radians(angle: i32) -> f64 {
    f64::from(angle) * (PI / f64::from(180 * 64))
}

/// 弧の角度の範囲は 16 bit の欄の和なので、32 ビットに収まる。
fn narrowed(angle: i64) -> i32 {
    sake_num::Clamped::clamped(angle)
}

pub(super) fn cosine(angle: i64) -> f64 {
    libm::cos(radians(narrowed(angle)))
}

pub(super) fn sine(angle: i64) -> f64 {
    libm::sin(radians(narrowed(angle)))
}

/// 直角の倍数では丁度の値になる (`miZeroArcSetup` の `Dcos`)。
pub(super) fn exact_cosine(angle: i64) -> f64 {
    match angle {
        0 => 1.0,
        QUADRANT => 0.0,
        HALF => -1.0,
        _ if angle == QUADRANT + HALF => 0.0,
        _ => cosine(angle),
    }
}

pub(super) fn exact_sine(angle: i64) -> f64 {
    match angle {
        0 | HALF => 0.0,
        QUADRANT => 1.0,
        _ if angle == QUADRANT + HALF => -1.0,
        _ => sine(angle),
    }
}
