//! 整数の床と天井への除算。GDI の固定小数点の走査、DirectDraw のラスタ、TrueType の走査変換が使う。
//!
//! Rust の `/` は 0 へ向けて切り捨て、`div_euclid` は除数が負のとき床でも天井でもない。どちらへ丸めるかを
//! 名前で選べるように、床 ([`floor_div`]) と天井 ([`ceil_div`]) をここだけに置く。除数の符号は問わない。除数が 0 か、商があふれる (最小値 ÷ -1) ときは 0。

/// 床と天井への除算を持つ符号つきの整数。
pub trait Divide: Copy {
    /// # 契約
    /// - 拒む: 除数が 0 か商があふれれば 0
    /// - 後: `self / divisor` を負の無限大へ丸めた値 @test(floor_and_ceil_bracket_the_quotient)
    #[must_use]
    fn floor_by(self, divisor: Self) -> Self;
    /// # 契約
    /// - 拒む: 除数が 0 か商があふれれば 0
    /// - 後: `self / divisor` を正の無限大へ丸めた値 @test(floor_and_ceil_bracket_the_quotient)
    #[must_use]
    fn ceil_by(self, divisor: Self) -> Self;
}

/// 符号つきの整数の型ごとの [`Divide`]。
macro_rules! divide {
    ($($int:ty),*) => {$(
        impl Divide for $int {
            fn floor_by(self, divisor: $int) -> $int {
                match (self.checked_div(divisor), self.checked_rem(divisor)) {
                    (Some(quotient), Some(rest)) if rest != 0 && (rest < 0) != (divisor < 0) => quotient.saturating_sub(1),
                    (Some(quotient), _) => quotient,
                    (None, _) => 0,
                }
            }

            fn ceil_by(self, divisor: $int) -> $int {
                match (self.checked_div(divisor), self.checked_rem(divisor)) {
                    (Some(quotient), Some(rest)) if rest != 0 && (rest < 0) == (divisor < 0) => quotient.saturating_add(1),
                    (Some(quotient), _) => quotient,
                    (None, _) => 0,
                }
            }
        }
    )*};
}
// i8 は Kani の証明のため (同じ本体を全ての値で確かめる)。
divide!(i8, i32, i64, i128);

/// 床への除算。
///
/// # 契約
/// - 拒む: 除数が 0 か商があふれれば 0
/// - 後: `value / divisor` を負の無限大へ丸めた値 @test(floor_and_ceil_bracket_the_quotient)
#[must_use]
pub fn floor_div<T: Divide>(value: T, divisor: T) -> T {
    value.floor_by(divisor)
}

/// 天井への除算。
///
/// # 契約
/// - 拒む: 除数が 0 か商があふれれば 0
/// - 後: `value / divisor` を正の無限大へ丸めた値 @test(floor_and_ceil_bracket_the_quotient)
#[must_use]
pub fn ceil_div<T: Divide>(value: T, divisor: T) -> T {
    value.ceil_by(divisor)
}

/// 数 `value` の下の 32 ビット (32 ビットで回る語を 64 ビットで持つときの切り出し)。
#[must_use]
pub const fn low32(value: i64) -> u32 {
    let [a, b, c, d, ..] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{ceil_div, floor_div};

    /// `low·d` と `high·d` の間 (d の符号で向きが変わる) に `a` があるか。`strict_low` なら下の端を含まない。
    fn between(a: i128, d: i128, low: i128, high: i128, strict_low: bool) -> bool {
        let (Some(low), Some(high)) = (low.checked_mul(d), high.checked_mul(d)) else { return false };
        let (low, high) = if d > 0 { (low, high) } else { (high, low) };
        if d > 0 {
            (if strict_low { low < a } else { low <= a }) && (if strict_low { a <= high } else { a < high })
        } else {
            (if strict_low { low <= a } else { low < a }) && (if strict_low { a < high } else { a <= high })
        }
    }

    /// 小さい範囲の全ての組で、床と天井の商が有理数の商を挟む。0 の除数とあふれは 0。i32・i64・i128 で同じ。
    #[test]
    fn floor_and_ceil_bracket_the_quotient() {
        for a in -40i64..=40 {
            for d in (-9i64..=9).filter(|d| *d != 0) {
                let (floor, ceil) = (floor_div(a, d), ceil_div(a, d));
                assert_eq!(floor == ceil, a.checked_rem(d) == Some(0), "{a}/{d}");
                let (wa, wd) = (i128::from(a), i128::from(d));
                assert!(between(wa, wd, i128::from(floor), i128::from(floor).saturating_add(1), false), "floor {a}/{d}");
                assert!(between(wa, wd, i128::from(ceil).saturating_sub(1), i128::from(ceil), true), "ceil {a}/{d}");
                assert_eq!(i64::from(floor_div(i32::try_from(a).unwrap(), i32::try_from(d).unwrap())), floor);
                assert_eq!(i64::from(ceil_div(i32::try_from(a).unwrap(), i32::try_from(d).unwrap())), ceil);
                assert_eq!(floor_div(wa, wd), i128::from(floor));
                assert_eq!(ceil_div(wa, wd), i128::from(ceil));
            }
            assert_eq!((floor_div(a, 0), ceil_div(a, 0)), (0, 0));
        }
        assert_eq!((floor_div(i64::MIN, -1), ceil_div(i128::MIN, -1)), (0, 0));
    }
}
