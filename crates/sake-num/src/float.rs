//! 倍精度から単精度への変え方。ビット列から作る (丸めと範囲の外の値を書き表すため)。

#[cfg(kani)]
mod proofs;

/// 倍精度の指数の、単精度の最も小さい正規の数の値。
const SMALLEST: u64 = 897;

/// 倍精度の値を最も近い単精度の値にする。
///
/// # 契約
/// - 後: 最も近い単精度の値 (中央は偶数)。大きすぎる値は無限大、NaN は NaN @test(doubles_become_the_nearest_singles) @kani(num_narrow)
#[must_use]
pub const fn narrow(value: f64) -> f32 {
    if value.is_nan() {
        return f32::NAN;
    }
    let sign = if value.is_sign_negative() { 0x8000_0000 } else { 0 };
    let bits = value.to_bits() & (u64::MAX >> 1);
    let exponent = bits >> 52;
    let above = exponent.saturating_sub(SMALLEST);
    if above > 253 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    // 暗黙の 1 を足した仮数から落とすビット数。単精度の正規の数なら 29、それより小さければ指数の足りない分だけ多い。
    let drop = SMALLEST.saturating_sub(exponent).saturating_add(29);
    if exponent == 0 || drop > 53 {
        return f32::from_bits(sign);
    }
    let whole = bits & (u64::MAX >> 12) | 1 << 52;
    // 落とすビットの半分より 1 小さい数と、残るビットの一番下を足すと、中央は偶数へ寄る。繰り上がりは指数に入る。
    let odd = whole >> drop & 1;
    let half = (1u64 << drop.saturating_sub(1)).saturating_sub(1);
    let rounded = whole.saturating_add(half).saturating_add(odd) >> drop;
    let [a, b, c, d, ..] = rounded.saturating_add(above << 23).to_le_bytes();
    f32::from_bits(sign | u32::from_le_bytes([a, b, c, d]))
}

#[cfg(test)]
mod tests {
    use super::narrow;

    #[test]
    fn doubles_become_the_nearest_singles() {
        // 1 と次の単精度の数の中央は偶数へ、中央を超えれば上へ。最も大きい単精度の数の隣の中央からは無限大。
        let step = f64::from(f32::EPSILON);
        assert_eq!([1.0 + step / 2.0, 1.0 + step * 1.5, 1.0 + step * 0.501].map(narrow), [1.0, 1.0 + 2.0 * f32::EPSILON, 1.0 + f32::EPSILON]);
        assert_eq!([3.402_823_5e38, 3.402_823_6e38, -1e300, f64::INFINITY].map(narrow), [f32::MAX, f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY]);
        assert_eq!([1e-45, 7e-46, -1e-300, -0.0, 1.0e-40].map(|value| narrow(value).to_bits()), [1, 0, 0x8000_0000, 0x8000_0000, 1e-40f32.to_bits()]);
        assert!(narrow(f64::NAN).is_nan());
    }
}
