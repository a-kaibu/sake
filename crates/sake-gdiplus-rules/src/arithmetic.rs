//! GDI+ の単精度の計算の丸めの向き。プロセスのビット幅で選ぶ (guest/x64gdipmath.golden、guest/x64gdipcap.golden)。

use sake_vector::real::{Lowered, Real, Single};

/// GDI+ の単精度の計算の丸めの向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arithmetic {
    /// 最も近い値へ丸める (x86 の GDI+)。
    Nearest,
    /// 負の無限大の方向へ丸める (x64 の GDI+)。
    Lowered,
}

impl Arithmetic {
    /// 符号つき整数の REAL (CVTSI2SS)。
    #[must_use]
    pub fn whole(self, value: i32) -> Real {
        match self {
            Arithmetic::Nearest => Real::from_int(value),
            Arithmetic::Lowered => Lowered::whole(value).real(),
        }
    }

    /// 点の座標を INT に直す: 0.5 を足して負の無限大の方向へ丸める。
    #[must_use]
    pub fn to_int(self, value: Real) -> u32 {
        match self {
            Arithmetic::Nearest => value.to_int(),
            Arithmetic::Lowered => (Lowered::of(value) + Lowered::of(Real::HALF)).real().floored().cast_unsigned(),
        }
    }

    /// `a` と `b` の和。
    #[must_use]
    pub fn sum(self, a: Real, b: Real) -> Real {
        match self {
            Arithmetic::Nearest => a + b,
            Arithmetic::Lowered => (Lowered::of(a) + Lowered::of(b)).real(),
        }
    }

    /// `a` と `b` の積。
    #[must_use]
    pub fn product(self, a: Real, b: Real) -> Real {
        match self {
            Arithmetic::Nearest => a * b,
            Arithmetic::Lowered => (Lowered::of(a) * Lowered::of(b)).real(),
        }
    }

    /// `a` を `b` で割った数。
    #[must_use]
    pub fn quotient(self, a: Real, b: Real) -> Real {
        match self {
            Arithmetic::Nearest => a / b,
            Arithmetic::Lowered => (Lowered::of(a) / Lowered::of(b)).real(),
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn the_lowered_product_is_not_above_the_exact_one(a in -1.0e6_f32..1.0e6, b in -1.0e6_f32..1.0e6) {
            let made = Arithmetic::Lowered.product(Real::from_bits(a.to_bits()), Real::from_bits(b.to_bits()));
            let exact = f64::from(a) * f64::from(b);
            prop_assert!(f64::from(f32::from_bits(made.bits())) <= exact);
        }

        #[test]
        fn the_lowered_sum_is_not_above_the_exact_one(a in -1.0e6_f32..1.0e6, b in -1.0e6_f32..1.0e6) {
            let exact = f64::from(a) + f64::from(b);
            let lowered = f32::from_bits(Arithmetic::Lowered.sum(Real::of(a), Real::of(b)).bits());
            prop_assert!(f64::from(lowered) <= exact);
            let nearest = f32::from_bits(Arithmetic::Nearest.sum(Real::of(a), Real::of(b)).bits());
            prop_assert!(lowered <= nearest);
        }

        #[test]
        fn the_lowered_quotient_is_not_above_the_exact_one(a in 1_u16.., b in 1_u16..) {
            let exact = f64::from(a) / f64::from(b);
            let (x, y) = (Real::from_int(i32::from(a)), Real::from_int(i32::from(b)));
            let lowered = f32::from_bits(Arithmetic::Lowered.quotient(x, y).bits());
            prop_assert!(f64::from(lowered) <= exact);
            prop_assert!(f64::from(f32::from_bits(lowered.to_bits().wrapping_add(1))) > exact);
            let nearest = f32::from_bits(Arithmetic::Nearest.quotient(x, y).bits());
            prop_assert!(nearest == lowered || nearest.to_bits() == lowered.to_bits().wrapping_add(1));
        }
    }
}
