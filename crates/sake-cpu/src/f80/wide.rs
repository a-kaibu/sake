//! 超越関数の途中の計算に使う、128 ビットの仮数の浮動小数点数。
//!
//! 値は `(-1)^negative × mantissa × 2^(exponent - 127)` で、0 でなければ仮数の最上位のビットが立つ
//! (正規化)。足し算・掛け算・割り算は外へ出たビットを切り捨てるので、一回の誤差は最後のビットの
//! 一つ分 (2^-127 の相対誤差) より小さい。結果の 64 ビットの仮数へ丸めるまでに数十回の演算を重ねても、
//! 誤差は丸めに使う下の 64 ビットの中に収まる。

use super::{BIAS, F80, Precision, Rounded, Rounding, low, round_pack};

/// 級数を打ち切る項の大きさ (指数の差)。基準より 2^-140 小さい項は 128 ビットの仮数の外。
pub(super) const NEGLIGIBLE: i32 = 140;

/// 128 ビットの仮数の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wide {
    /// 負か。
    pub negative: bool,
    /// 指数 (偏りなし。仮数の最上位のビットの重みが 2^exponent)。
    pub exponent: i32,
    /// 仮数 (0 でなければ最上位のビットが立つ)。
    pub mantissa: u128,
}

impl Wide {
    /// 0。
    pub const ZERO: Wide = Wide { negative: false, exponent: 0, mantissa: 0 };
    /// 1。
    pub const ONE: Wide = Wide { negative: false, exponent: 0, mantissa: 1 << 127 };

    /// 仮数を正規化した値。
    ///
    /// # 契約
    /// - 後: `mantissa × 2^(exponent - 127)` に符号 `negative` をつけた値 (仮数を左へ寄せ、指数を寄せた分だけ減らす)。仮数が 0 なら 0 @test(wide_arithmetic_matches_exact_fractions)
    ///
    /// 篩型で絞らない: 指数と仮数は値のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(bool, i32, u128) -> Wide)]
    pub const fn new(negative: bool, exponent: i32, mantissa: u128) -> Wide {
        if mantissa == 0 {
            return Wide::ZERO;
        }
        let zeros = mantissa.leading_zeros();
        Wide { negative, exponent: exponent.wrapping_sub(crate::count_to_i32(zeros)), mantissa: mantissa << zeros }
    }

    /// 0 でない有限の 80 ビットの値から (誤差なし)。
    ///
    /// # 契約
    /// - 前: `value` は 0 でない有限の値 @caller
    /// - 後: `value` と等しい値 @test(trig_matches_the_host_libm_within_an_ulp)
    pub fn from_f80(value: F80) -> Wide {
        let (exponent, significand) = value.unpack();
        Wide::new(value.negative(), exponent.wrapping_sub(BIAS), u128::from(significand) << 64)
    }

    /// 符号つきの整数 `value × 2^-scale` から (誤差なし)。
    ///
    /// # 契約
    /// - 後: `value × 2^-scale` と等しい値 @test(wide_arithmetic_matches_exact_fractions)
    ///
    /// 篩型で絞らない: 固定小数点からの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(i128, i32) -> Wide)]
    pub const fn from_fixed(value: i128, scale: i32) -> Wide {
        Wide::new(value.is_negative(), 127i32.wrapping_sub(scale), value.unsigned_abs())
    }

    /// 0 か。
    ///
    /// # 契約
    /// - 後: 仮数が 0 なら真 @test(wide_arithmetic_matches_exact_fractions)
    pub const fn is_zero(self) -> bool {
        self.mantissa == 0
    }

    /// 級数の項として無視できるか: 0 か、2^`scale` より 2^-[`NEGLIGIBLE`] 倍以上小さい (128 ビットの仮数の外)。
    ///
    /// # 契約
    /// - 後: 0 か、指数が `scale - NEGLIGIBLE` より小さければ真 @test(negligible_terms_are_zero_or_below_the_mantissa)
    ///
    /// 篩型で絞らない: 指数は値のビットの並びで、添字・長さには使わない
    #[flux_rs::spec(fn(Self, i32) -> bool)]
    pub const fn negligible(self, scale: i32) -> bool {
        self.is_zero() || self.exponent < scale.wrapping_sub(NEGLIGIBLE)
    }

    /// 符号を反転した値。
    ///
    /// # 契約
    /// - 後: 絶対値が同じで符号が逆の値 (0 は 0) @test(wide_arithmetic_matches_exact_fractions)
    pub const fn neg(self) -> Wide {
        Wide { negative: !self.negative && self.mantissa != 0, exponent: self.exponent, mantissa: self.mantissa }
    }

    /// 積 (外へ出たビットは切り捨て)。
    ///
    /// # 契約
    /// - 後: `self × other` を 128 ビットの仮数へ切り捨てた値 @test(wide_arithmetic_matches_exact_fractions)
    pub fn mul(self, other: Wide) -> Wide {
        if self.is_zero() || other.is_zero() {
            return Wide::ZERO;
        }
        let (a1, a0) = (self.mantissa >> 64, u128::from(low(self.mantissa)));
        let (b1, b0) = (other.mantissa >> 64, u128::from(low(other.mantissa)));
        let (high, middle1, middle2, low_part) = (a1.wrapping_mul(b1), a1.wrapping_mul(b0), a0.wrapping_mul(b1), a0.wrapping_mul(b0));
        let (middle, carry) = middle1.overflowing_add(middle2);
        let (bottom, carry_low) = low_part.overflowing_add(middle << 64);
        let top = high.wrapping_add(middle >> 64).wrapping_add(u128::from(carry) << 64).wrapping_add(u128::from(carry_low));
        // 二つの仮数は 2^127 以上なので、積の上位 128 ビットは 2^126 以上。
        Wide::normalized_product(top, bottom, self.exponent.wrapping_add(other.exponent).wrapping_add(1), self.negative != other.negative)
    }

    /// 積の上位 128 ビット `top` と下位 `bottom` から、正規化して 128 ビットの仮数にする。
    ///
    /// # 契約
    /// - 前: `top` は 2^126 以上 @caller
    /// - 後: `(top:bottom) × 2^(exponent - 255)` を 128 ビットの仮数へ切り捨てた値
    ///
    /// 篩型で絞らない: 正規化はビットのずらしで、値は篩型に載らない
    #[flux_rs::spec(fn(u128, u128, i32, bool) -> Wide)]
    const fn normalized_product(top: u128, bottom: u128, exponent: i32, negative: bool) -> Self {
        if top >> 127 != 0 {
            Wide { negative, exponent, mantissa: top }
        } else {
            // top を一つ左へずらすと最下位のビットが空くので、bottom の最上位のビットを足す (空いたビットへ足すので回り込まない)。
            Wide { negative, exponent: exponent.wrapping_sub(1), mantissa: (top << 1).wrapping_add(bottom >> 127) }
        }
    }

    /// 和 (外へ出たビットは切り捨て)。
    ///
    /// # 契約
    /// - 後: `self + other` を 128 ビットの仮数へ 0 へ向けて切り捨てた値 (小さい方の外へ出たビットは、足すなら捨て、引くなら切り上げる) @test(wide_arithmetic_matches_exact_fractions)
    pub fn add(self, other: Wide) -> Wide {
        if self.is_zero() {
            return other;
        }
        if other.is_zero() {
            return self;
        }
        let (big, small) = if (self.exponent, self.mantissa) >= (other.exponent, other.mantissa) { (self, other) } else { (other, self) };
        let shift = u32::try_from(big.exponent.wrapping_sub(small.exponent)).unwrap_or(u32::MAX);
        if big.negative == small.negative {
            // 一つ右へずらした仮数で足し、桁上がりの場所を空ける。
            let s = small.mantissa.checked_shr(shift.saturating_add(1)).unwrap_or(0);
            Wide::new(big.negative, big.exponent.wrapping_add(1), (big.mantissa >> 1).wrapping_add(s))
        } else {
            // 差は大きい方より小さいので、ずらさずに引ける (負にならないので飽和はしない)。引く数の外へ出たビットは切り上げる。そうしないと
            // 差が真の値より大きくなり、0 へ向けた切り捨てにならない (指数が同じなら外へ出るビットは無い)。
            let s = small.mantissa.checked_shr(shift).unwrap_or(0);
            let lost = s.checked_shl(shift).unwrap_or(0) != small.mantissa;
            Wide::new(big.negative, big.exponent, big.mantissa.saturating_sub(s).saturating_sub(u128::from(lost)))
        }
    }

    /// 商 (外へ出たビットは切り捨て)。0 で割ると 0。
    ///
    /// # 契約
    /// - 後: `self ÷ other` を 128 ビットの仮数へ切り捨てた値。`other` が 0 なら 0 @test(wide_arithmetic_matches_exact_fractions)
    pub fn div(self, other: Wide) -> Wide {
        if self.is_zero() || other.is_zero() {
            return Wide::ZERO;
        }
        // 一桁ずつの割り算で floor(被除数 × 2^127 ÷ 除数) を求める。余りは除数の 2 倍より小さいので、
        // 左へずらした余りの 129 ビット目を `carry` で持つ (立っていれば必ず引け、引いた後は除数より小さい)。
        let divisor = other.mantissa;
        let mut rest = self.mantissa;
        let mut carry = false;
        let mut quotient = 0u128;
        for _ in 0..128 {
            let take = carry || rest >= divisor;
            if take {
                rest = rest.wrapping_sub(divisor);
            }
            quotient = (quotient << 1) | u128::from(take);
            carry = rest >> 127 != 0;
            rest <<= 1;
        }
        Wide::new(self.negative != other.negative, self.exponent.wrapping_sub(other.exponent), quotient)
    }

    /// 小さい正の整数で割る (外へ出たビットは切り捨て)。
    ///
    /// # 契約
    /// - 後: `self ÷ divisor` を 128 ビットの仮数へ切り捨てた値。`divisor` が 0 なら 0 @test(wide_arithmetic_matches_exact_fractions)
    ///
    /// 篩型で絞らない: 割り算はビットの並びの算術で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, u64) -> Wide)]
    pub fn div_small(self, divisor: u64) -> Wide {
        if self.is_zero() || divisor == 0 {
            return Wide::ZERO;
        }
        let d = u128::from(divisor);
        let high = self.mantissa.checked_div(d).unwrap_or(0);
        let rest = self.mantissa.checked_rem(d).unwrap_or(0);
        // rest < divisor < 2^64 なので、rest × 2^64 は 128 ビットに収まる。
        let more = (rest << 64).checked_div(d).unwrap_or(0);
        // 商は high × 2^64 + more。high は 2^127 ÷ divisor 以上なので 2^63 以上 (先頭の 0 は 64 個まで)。
        let zeros = high.leading_zeros();
        let mantissa = match zeros {
            0 => high,
            _ => (high << zeros) | more.checked_shr(64u32.saturating_sub(zeros)).unwrap_or(0),
        };
        Wide { negative: self.negative, exponent: self.exponent.wrapping_sub(crate::count_to_i32(zeros)), mantissa }
    }

    /// 80 ビットの値へ、精度と方向で丸める。`inexact` なら、下のビットが全て 0 でも不正確にする。
    ///
    /// # 契約
    /// - 後: 値を精度 `precision` と方向 `rounding` で丸めた 80 ビットの値と例外と切り上げたか。0 は符号つきの 0 で例外なし。`inexact` なら仮数の下の最下位を 1 にして丸める (値が厳密でないことを知らせる) @test(trig_matches_the_host_libm_within_an_ulp)
    pub fn round(self, inexact: bool, precision: Precision, rounding: Rounding) -> Rounded {
        if self.is_zero() {
            return Rounded::exact(F80::zero(self.negative));
        }
        let extra = low(self.mantissa) | u64::from(inexact);
        round_pack(self.negative, self.exponent.wrapping_add(BIAS), low(self.mantissa >> 64), extra, precision, rounding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// `a` と `b` の差が `b` の 2^-bits 倍以下か。
    fn close(a: Wide, b: Wide, bits: i32) -> bool {
        let difference = a.add(b.neg());
        difference.is_zero() || difference.exponent <= b.exponent - bits
    }

    /// 二つの 64 ビットの桁に分けた筆算で求めた、128 ビットどうしの厳密な積 (上位、下位)。
    fn exact_product(a: u128, b: u128) -> (u128, u128) {
        let digits = |x: u128| [x & u128::from(u64::MAX), x >> 64];
        let (a, b) = (digits(a), digits(b));
        let mut out = [0u128; 4];
        for (i, &x) in a.iter().enumerate() {
            let mut carry = 0u128;
            for (j, &y) in b.iter().enumerate() {
                let sum = x * y + out[i + j] + carry;
                out[i + j] = sum & u128::from(u64::MAX);
                carry = sum >> 64;
            }
            out[i + 2] += carry;
        }
        (out[2] | (out[3] << 64), out[0] | (out[1] << 64))
    }

    proptest! {
        /// 積は厳密な 256 ビットの積の上位 128 ビットを (最上位が立つよう一つずらして) 切り捨てたもの。
        #[test]
        fn products_truncate_the_exact_double_width_product(a in (1u128 << 127)..=u128::MAX, b in (1u128 << 127)..=u128::MAX, ea in -50i32..50, eb in -50i32..50, sa: bool, sb: bool) {
            let (high, low) = exact_product(a, b);
            let want = if high >> 127 == 0 { ((high << 1) | (low >> 127), ea + eb) } else { (high, ea + eb + 1) };
            let got = Wide { negative: sa, exponent: ea, mantissa: a }.mul(Wide { negative: sb, exponent: eb, mantissa: b });
            prop_assert_eq!((got.mantissa, got.exponent, got.negative), (want.0, want.1, sa != sb));
        }
    }

    /// 丸めでは、下位 64 ビットの外の不正確 (`inexact`) も半分より大きいかの判定に入る: 下位が半分と最下位の
    /// ビットなら、不正確が立っても半分より大きいまま (偶数への丸めにしない)。
    #[test]
    fn inexact_bits_join_the_low_half_when_rounding() {
        let w = Wide { negative: false, exponent: 0, mantissa: (0x8000_0000_0000_0002u128 << 64) | 0x8000_0000_0000_0001 };
        let rounded = w.round(true, Precision::Extended, Rounding::Nearest);
        assert_eq!(rounded.value.significand, 0x8000_0000_0000_0003, "半分より大きいので切り上げる");
        let half = Wide { mantissa: (0x8000_0000_0000_0002u128 << 64) | 0x8000_0000_0000_0000, ..w };
        assert_eq!(half.round(false, Precision::Extended, Rounding::Nearest).value.significand, 0x8000_0000_0000_0002, "丁度の半分は偶数へ");
        assert_eq!(half.round(true, Precision::Extended, Rounding::Nearest).value.significand, 0x8000_0000_0000_0003, "外の不正確で半分より大きい");
    }

    /// 無視できる項は 0 (指数によらない) か、基準より 2^-140 倍より小さいもの (境目の指数の両側を確かめる)。
    #[test]
    fn negligible_terms_are_zero_or_below_the_mantissa() {
        let at = |exponent: i32| Wide { negative: false, exponent, mantissa: 1 << 127 };
        for scale in [-300i32, -1, 0, 5, 300] {
            assert!(Wide::ZERO.negligible(scale));
            assert!(Wide { exponent: scale + 1000, ..Wide::ZERO }.negligible(scale));
            assert!(at(scale - NEGLIGIBLE - 1).negligible(scale));
            assert!(!at(scale - NEGLIGIBLE).negligible(scale));
            assert!(!at(scale).negligible(scale));
        }
    }

    proptest! {
        #[test]
        fn wide_arithmetic_matches_exact_fractions(a in any::<i64>(), b in any::<i64>(), scale in -200i32..200, d in 1u64..=u64::MAX, odd in (1u64 << 61)..(1u64 << 62)) {
            let (x, y) = (Wide::from_fixed(i128::from(a), scale), Wide::from_fixed(i128::from(b), scale));
            // 64 ビットの整数どうしの積・和は 128 ビットに厳密に収まる。
            prop_assert_eq!(x.mul(y), Wide::from_fixed(i128::from(a) * i128::from(b), scale * 2));
            prop_assert_eq!(x.add(y), Wide::from_fixed(i128::from(a) + i128::from(b), scale));
            prop_assert_eq!(Wide::from_fixed(i128::from(a) << 40, scale + 40), x);
            // 商は掛け戻すと元の値に 2^-125 まで近い。
            prop_assume!(a != 0 && b != 0);
            prop_assert!(close(x.div(y).mul(y), x, 125));
            prop_assert!(close(x.div_small(d).mul(Wide::from_fixed(i128::from(d), 0)), x, 125));
            // 外へ出るほど小さい値を引くと、0 へ向けて切り捨てた一つ下の値になる。
            let big = Wide::from_fixed(i128::from(odd * 2 + 1), 0);
            let below = Wide { mantissa: big.mantissa - 1, ..big };
            prop_assert_eq!(big.add(Wide::from_fixed(-i128::from(d), 200)), below);
            prop_assert_eq!(big.add(Wide::from_fixed(i128::from(d), 200)), big);
        }
    }
}
