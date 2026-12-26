//! 一つの値の計算。どれも CI の Windows の ProcessVertices の結果 (guest/d3d8vs.golden) と一致する形。
//!
//! 数は単精度で一歩ずつ丸め、非数は x86 の SSE の決まりで伝える (左の入力の非数、次に右の入力の非数、どちらも無ければ 0xFFC00000)。
//! ホストが Wasm でも同じ語になるように、非数はここで組み立てる。

#[cfg(test)]
mod tests;

/// x86 の既定の非数。
const DEFAULT_NAN: u32 = 0xFFC0_0000;
/// 非数を静かにする桁。
const QUIET: u32 = 0x0040_0000;
/// 単精度の 1 / ln 2。
const PER_LN2: f32 = std::f32::consts::LOG2_E;
/// lit の指数の限り。
const LIT_POWER: f32 = 127.996_1;
/// 部分の精度の答えで残す桁。
const PARTIAL: u32 = 0xFFFF_FF00;

/// 計算の結果 `result` を、入力 `a` と `b` の非数の決まりで整える。
fn settle(result: f32, a: f32, b: f32) -> f32 {
    if !result.is_nan() {
        result
    } else if a.is_nan() {
        f32::from_bits(a.to_bits() | QUIET)
    } else if b.is_nan() {
        f32::from_bits(b.to_bits() | QUIET)
    } else {
        f32::from_bits(DEFAULT_NAN)
    }
}

/// 足し算。
#[must_use]
pub fn add(a: f32, b: f32) -> f32 {
    settle(a + b, a, b)
}

/// 掛け算。
#[must_use]
pub fn mul(a: f32, b: f32) -> f32 {
    settle(a * b, a, b)
}

/// 小さい方。`a < b` が偽なら (非数を含む) `b`。
#[must_use]
pub fn min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// 大きい方。`a >= b` が偽なら (非数を含む) `b`。
#[must_use]
pub fn max(a: f32, b: f32) -> f32 {
    if a >= b { a } else { b }
}

/// `a < b` なら 1、ほかは 0。
#[must_use]
pub fn less(a: f32, b: f32) -> f32 {
    if a < b { 1.0 } else { 0.0 }
}

/// `a >= b` なら 1、ほかは 0。
#[must_use]
pub fn not_less(a: f32, b: f32) -> f32 {
    if a >= b { 1.0 } else { 0.0 }
}

/// 逆数。0 (どちらの符号でも) は単精度の最大の値。
#[must_use]
pub fn reciprocal(a: f32) -> f32 {
    if a == 0.0 { f32::MAX } else { settle(1.0 / a, a, a) }
}

/// 平方根の逆数。大きさを取る。0 は単精度の最大の値。
#[must_use]
pub fn reciprocal_root(a: f32) -> f32 {
    if a == 0.0 { f32::MAX } else { settle(1.0 / a.abs().sqrt(), a, a) }
}

/// 2 の累乗。倍精度で求めて単精度に丸める。
#[must_use]
pub fn power_of_two(a: f32) -> f32 {
    settle(libm::pow(2.0, f64::from(a)) as f32, a, a)
}

/// 大きさの 2 を底とする対数。単精度の自然対数に単精度の 1 / ln 2 を掛ける。0 は単精度の最小の値。
#[must_use]
pub fn log_two(a: f32) -> f32 {
    if a == 0.0 { f32::MIN } else { settle(libm::log(f64::from(a.abs())) as f32 * PER_LN2, a, a) }
}

/// 整数へ切り下げる。
#[must_use]
pub fn floor(a: f32) -> f32 {
    settle(a.floor(), a, a)
}

/// 小数の部分 `a - floor(a)`。
#[must_use]
pub fn fraction(a: f32) -> f32 {
    settle(a - a.floor(), a, a)
}

/// 下の 8 桁を落とした値 (expp と logp の z)。非数はそのまま。
#[must_use]
pub fn partial(a: f32) -> f32 {
    if a.is_nan() { a } else { f32::from_bits(a.to_bits() & PARTIAL) }
}

/// logp の x (指数部の値) と y (1 以上 2 未満の仮数)。
#[must_use]
pub fn split(a: f32) -> (f32, f32) {
    if a == 0.0 {
        (f32::MIN, 1.0)
    } else {
        let bits = a.to_bits();
        let exponent = i16::try_from((bits >> 23) & 0xFF).map_or(0.0, f32::from) - 127.0;
        (exponent, f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000))
    }
}

/// lit の z: `y` の `power` 乗。指数は ±127.9961 に切る。
#[must_use]
pub fn lit_power(y: f32, power: f32) -> f32 {
    let power = if power > LIT_POWER {
        LIT_POWER
    } else if power < -LIT_POWER {
        -LIT_POWER
    } else {
        power
    };
    settle(libm::pow(f64::from(y), f64::from(power)) as f32, y, power)
}
