//! 割り算の性質。Kani は 8 ビットの全ての入力を証明する (src/proofs.rs)。16・32 ビットは
//! 割り算の回路が大きく証明が CI の時間に収まらないため、ここで無作為な入力と境界の値に
//! ついて、128 ビットで計算した商と余りに一致することを確かめる。

#[cfg(test)]
mod property {
use proptest::prelude::*;
use sake_cpu::alu::{self, DivideError};
use sake_cpu::Width;

fn check(width: Width, low: u32, high: u32, divisor: u32) -> Result<(), TestCaseError> {
    let mask = u128::from(width.mask());
    let dividend = ((u128::from(high) & mask) << width.bits()) | (u128::from(low) & mask);
    let wide_divisor = u128::from(divisor) & mask;
    match alu::div(width, alu::Pair { low, high }, divisor) {
        Ok((pair, _)) => {
            prop_assert_ne!(wide_divisor, 0);
            prop_assert_eq!(u128::from(pair.low), dividend / wide_divisor);
            prop_assert_eq!(u128::from(pair.high), dividend % wide_divisor);
        }
        Err(DivideError::ByZero) => prop_assert_eq!(wide_divisor, 0),
        Err(DivideError::Overflow) => {
            prop_assert_ne!(wide_divisor, 0);
            prop_assert!(dividend / wide_divisor > mask);
        }
    }
    Ok(())
}

/// 境界の値を多めに混ぜた 32 ビットの値。
fn value() -> impl Strategy<Value = u32> {
    prop_oneof![
        any::<u32>(),
        Just(0u32),
        Just(1u32),
        Just(0xFFFFu32),
        Just(0x1_0000u32),
        Just(0x7FFF_FFFFu32),
        Just(0x8000_0000u32),
        Just(u32::MAX),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 20_000, ..ProptestConfig::default() })]

    #[test]
    fn unsigned_division_is_exact_in_16_bits(low in value(), high in value(), divisor in value()) {
        check(Width::W16, low, high, divisor)?;
    }

    #[test]
    fn unsigned_division_is_exact_in_32_bits(low in value(), high in value(), divisor in value()) {
        check(Width::W32, low, high, divisor)?;
    }

    /// 商がちょうど幅に収まる境界: 被除数 = 除数 × 最大の商 + 余り。
    #[test]
    fn the_largest_quotient_is_not_an_overflow(divisor in 1u32..=u32::MAX, rest in any::<u32>()) {
        let remainder = rest % divisor;
        let dividend = u64::from(divisor) * u64::from(u32::MAX) + u64::from(remainder);
        let low = u32::try_from(dividend & 0xFFFF_FFFF).unwrap();
        let high = u32::try_from(dividend >> 32).unwrap();
        let (pair, _) = alu::div(Width::W32, alu::Pair { low, high }, divisor).unwrap();
        prop_assert_eq!((pair.low, pair.high), (u32::MAX, remainder));
    }
}
}
