//! 指数と剰余の命令 (FSCALE・FXTRACT・FPREM・FPREM1)。
//!
//! どれも二つの値の指数と仮数を整数として扱う。FSCALE は指数を足して丸め、FXTRACT は指数と仮数に分け、
//! FPREM・FPREM1 は仮数の整数の割り算の余りを返す (余りは常に厳密)。照らし合わせる相手は実機の x87
//! (checks/x86-oracle)。

use super::{BIAS, Class, Exceptions, F80, Precision, Rounded, Rounding, denormal_operands, nan_operands, round_pack};

/// FSCALE が指数に足す量の上限 (これより大きい量は、どの有限の値も桁あふれか 0 にする)。
const SCALE_LIMIT: i64 = 0x1_0000;

/// FPREM・FPREM1 の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remainder {
    /// ST(0) の新しい値と例外。
    pub value: Rounded,
    /// 商の下位 3 ビット (C0 = ビット 2、C3 = ビット 1、C1 = ビット 0)。`None` なら商を書かない。
    pub quotient: Option<u8>,
    /// 簡約が終わっていない (C2)。
    pub partial: bool,
}

/// FXTRACT の結果: ST(0) に入れる指数と、積む仮数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extracted {
    /// 指数 (偏りのない整数の値)。
    pub exponent: Rounded,
    /// 仮数 (指数を 0 にした同じ符号の値)。
    pub significand: Rounded,
}

impl Remainder {
    /// # 契約
    /// - 後: 値 `value`、商を書かず、簡約は終わった
    const fn special(value: Rounded) -> Remainder {
        Remainder { value, quotient: None, partial: false }
    }
}

impl F80 {
    /// FSCALE: `self × 2^trunc(by)`。
    ///
    /// # 契約
    /// - 後: NaN と受け付けない形は二つの値の NaN の規則。0 × 2^+∞ と ∞ × 2^-∞ は無効な演算。`by` が ±∞ なら `self` の符号の ∞ か 0、`self` が 0 か ∞ なら `self`。他は 0 へ向けて丸めた `by` を指数に足し、方向 `rounding` で 64 ビットの仮数へ丸めた値 (精度の制御は効かない。実機で確かめた)。どちらかが非正規化数なら DE。`by` が ±0 ならずらした値は無し @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn scale(self, by: F80, rounding: Rounding) -> Rounded {
        if let Some(special) = nan_operands(self, by) {
            return special;
        }
        let denormal = denormal_operands(self, by);
        let (zero, infinite) = (self.class() == Class::Zero, self.class() == Class::Infinity);
        if by.class() == Class::Infinity {
            // 0 × 2^+∞ と ∞ × 2^-∞ は無効な演算、他の 0 と ∞ はそのまま、有限の値は 0 か ∞。
            let result = if (zero && !by.negative()) || (infinite && by.negative()) {
                Rounded::invalid()
            } else if zero || infinite {
                Rounded::exact(self)
            } else if by.negative() {
                Rounded::exact(F80::zero(self.negative()))
            } else {
                Rounded::exact(F80::infinity(self.negative()))
            };
            return result.also(denormal);
        }
        if zero || infinite {
            return Rounded::exact(self).also(denormal);
        }
        let (exponent, significand) = self.unpack();
        let amount = by.truncated().clamp(-SCALE_LIMIT, SCALE_LIMIT);
        let exponent = exponent.saturating_add(i32::try_from(amount).unwrap_or(0));
        let rounded = round_pack(self.negative(), exponent, significand, 0, Precision::Extended, rounding).also(denormal);
        // ±0 でずらすときは、非正規化数でも下位桁あふれにしない (隠していなくても値はそのまま。実機で確かめた)。
        if by.class() == Class::Zero { Rounded { wrapped: None, ..rounded } } else { rounded }
    }

    /// 0 でない有限の値を 0 へ向けて丸めた整数 (`SCALE_LIMIT` を超える大きさは `SCALE_LIMIT` に、0 か NaN か無限大は 0)。
    ///
    /// # 契約
    /// - 後: 0 へ向けて丸めた整数。大きさが `SCALE_LIMIT` を超えれば同じ符号の `SCALE_LIMIT`、有限でない値と 0 は 0
    ///
    /// 篩型で絞らない: 切り捨てはビットのずらしで、値は篩型に載らない
    #[flux_rs::spec(fn(Self) -> i64)]
    fn truncated(self) -> i64 {
        if !matches!(self.class(), Class::Normal | Class::Denormal) {
            return 0;
        }
        let (exponent, significand) = self.unpack();
        let unbiased = exponent - BIAS;
        let magnitude = match unbiased {
            ..0 => 0,
            0..=16 => i64::try_from(significand >> (63 - unbiased)).unwrap_or(SCALE_LIMIT),
            _ => SCALE_LIMIT,
        };
        if self.negative() { magnitude.wrapping_neg() } else { magnitude }
    }

    /// FXTRACT: 指数と仮数に分ける。
    ///
    /// # 契約
    /// - 後: 受け付けない形は無効な演算で二つとも不定値。SNaN は無効な演算で二つとも静かにした NaN、静かな NaN は二つともそのまま。∞ は指数 +∞ と仮数 `self`。0 は 0 による除算で指数 -∞ と仮数 `self`。有限の値は偏りのない指数 (整数の値) と、指数を 0 にした同じ符号の仮数 (非正規化数は正規化し DE) @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn extract(self) -> Extracted {
        let both = |value: Rounded| Extracted { exponent: value, significand: value };
        match self.class() {
            Class::Unsupported => both(Rounded::invalid()),
            Class::Signaling => both(Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None }),
            Class::Quiet => both(Rounded::exact(self)),
            Class::Infinity => Extracted { exponent: Rounded::exact(F80::infinity(false)), significand: Rounded::exact(self) },
            Class::Zero => Extracted {
                exponent: Rounded { value: F80::infinity(true), raised: Exceptions::ZERO_DIVIDE, up: false, wrapped: None },
                significand: Rounded::exact(self),
            },
            Class::Normal | Class::Denormal => {
                let denormal = if self.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
                let (exponent, significand) = self.unpack();
                Extracted {
                    exponent: Rounded::exact(F80::from_i64(i64::from(exponent - BIAS))).also(denormal),
                    significand: Rounded::exact(F80::pack(self.negative(), 0x3FFF, significand)).also(denormal),
                }
            }
        }
    }

    /// FPREM (`nearest` なら FPREM1): `self` を `by` で割った余り。指数の差が 64 以上なら一部だけ簡約する。
    ///
    /// # 契約
    /// - 後: NaN と受け付けない形は二つの値の NaN の規則、`self` が ∞ か `by` が 0 なら無効な演算で不定値 (商は書かない)。`self` が 0 か `by` が ∞ なら `self` で商 0。他は指数の差 D が 64 より小さければ、0 へ向けて (`nearest` なら最も近い偶数へ) 丸めた商 Q で `self - by × Q` (厳密、0 なら `self` の符号) と Q の下位 3 ビット。D が 64 以上なら N = 32 + (D mod 32) として商を 2^(D-N) の単位で 0 へ向けて丸めて引き、簡約が終わっていない。どちらかが非正規化数なら DE。`by` が ∞ ならずらした値は無し @test(x87_instructions_match_the_real_cpu)
    #[must_use]
    pub fn remainder(self, by: F80, nearest: bool) -> Remainder {
        if let Some(special) = nan_operands(self, by) {
            return Remainder::special(special);
        }
        let denormal = denormal_operands(self, by);
        match (self.class(), by.class()) {
            // 非正規化数のオペランドでも DE は知らせない (実機で確かめた)。
            (Class::Infinity, _) | (_, Class::Zero) => return Remainder::special(Rounded::invalid()),
            (Class::Zero, _) => return Remainder { value: Rounded::exact(self).also(denormal), quotient: Some(0), partial: false },
            _ => {}
        }
        let ((ea, ma), (eb, mb)) = (self.unpack(), by.unpack());
        let difference = ea - eb;
        let negative = self.negative();
        let pack = |negative: bool, exponent: i32, rest: u64| {
            if rest == 0 {
                return Rounded::exact(F80::zero(self.negative()));
            }
            let zeros = rest.leading_zeros();
            let shift = i32::try_from(zeros).unwrap_or(0);
            round_pack(negative, exponent - shift, rest << zeros, 0, Precision::Extended, Rounding::Nearest)
        };
        if difference >= 64 {
            let n = 32i32.wrapping_add(difference & 31);
            let dividend = u128::from(ma) << n;
            let rest = dividend.checked_rem(u128::from(mb)).unwrap_or(0);
            let value = pack(negative, ea.wrapping_sub(n), u64::try_from(rest).unwrap_or(0)).also(denormal);
            return Remainder { value, quotient: Some(0), partial: true };
        }
        if difference < 0 {
            // |self| < |by|: 商は 0。FPREM1 は |self| が |by| の半分より大きければ商 1 (半分ちょうどなら偶数の 0)。
            let half = difference == -1 && ma > mb;
            if !(nearest && half) || by.class() == Class::Infinity {
                // 擬似非正規化数は正規化した形になる (実機で確かめた)。∞ で割った余りは、非正規化数でも
                // 下位桁あふれにしない (隠していなくても値はそのまま。実機で確かめた)。
                let value = pack(negative, ea, ma).also(denormal);
                let value = if by.class() == Class::Infinity { Rounded { wrapped: None, ..value } } else { value };
                return Remainder { value, quotient: Some(0), partial: false };
            }
            // |by| - |self| は by の指数で表せる。
            let rest = (u128::from(mb) << 1).saturating_sub(u128::from(ma));
            let value = pack(!negative, eb - 1, u64::try_from(rest).unwrap_or(0)).also(denormal);
            return Remainder { value, quotient: Some(1), partial: false };
        }
        let shift = u32::try_from(difference).unwrap_or(0);
        let dividend = u128::from(ma) << shift;
        let divisor = u128::from(mb);
        let (mut quotient, mut rest) = (dividend.checked_div(divisor).unwrap_or(0), dividend.checked_rem(divisor).unwrap_or(0));
        let mut sign = negative;
        // 余りは除数 (2^64 未満) より小さいので、2 倍しても桁あふれしない。
        if nearest && (rest << 1 > divisor || (rest << 1 == divisor && quotient & 1 != 0)) {
            quotient = quotient.wrapping_add(1);
            rest = divisor.saturating_sub(rest);
            sign = !sign;
        }
        let value = pack(sign, eb, u64::try_from(rest).unwrap_or(0)).also(denormal);
        Remainder { value, quotient: Some(u8::try_from(quotient & 7).unwrap_or(0)), partial: false }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::of;
    use super::*;

    /// FSCALE の倍率は 0 へ向けて丸めた整数 (大きさは SCALE_LIMIT まで、有限でない値と 0 は 0)。
    #[test]
    fn scale_amounts_truncate_toward_zero_up_to_the_limit() {
        for (x, want) in [(3.75, 3), (-3.75, -3), (0.5, 0), (-0.5, 0), (1.0, 1), (65_535.9, 65_535), (-65_535.9, -65_535), (65_536.0, SCALE_LIMIT), (1.0e10, SCALE_LIMIT), (-1.0e10, -SCALE_LIMIT)] {
            assert_eq!(of(x).truncated(), want, "{x}");
        }
        assert_eq!((F80::zero(true).truncated(), F80::INDEFINITE.truncated(), of(f64::INFINITY).truncated()), (0, 0, 0));
    }

    /// 指数の差 D が 64 以上の FPREM は、N = 32 + (D mod 32) として商を 2^(D-N) の単位で 0 へ向けて丸めて引く
    /// (簡約が終わっていない)。2^100 ÷ 3 は D = 99、N = 35 で余りは 2^64 × (2^36 mod 3) = 2^64。2^70 ÷ 3 は
    /// D = 69、N = 37 で 2^32 × (2^38 mod 3) = 2^32。差が 64 より小さければ最後まで簡約する。
    #[test]
    fn large_exponent_differences_reduce_partially() {
        for (x, want) in [(100, 64), (70, 32)] {
            let r = of(libm::ldexp(1.0, x)).remainder(of(3.0), false);
            assert_eq!((r.value.value, r.partial, r.quotient), (of(libm::ldexp(1.0, want)), true, Some(0)), "2^{x}");
        }
        let r = of(libm::ldexp(1.0, 63)).remainder(of(3.0), false);
        assert_eq!((r.value.value, r.partial), (of(2.0), false), "2^63 mod 3 = 2");
    }
}
