//! 80 ビットの値と、整数・IEEE の単精度と倍精度の間の変換、整数への丸め、比較。

use core::cmp::Ordering;

use super::{BIAS, Class, Exceptions, F80, INTEGER, Rounded, Rounding, denormal_operands, jam, shift_round};

impl F80 {
    /// 整数への丸め (FRNDINT)。結果は 80 ビットの値。
    #[must_use]
    pub fn round_int(self, rounding: Rounding) -> Rounded {
        match self.class() {
            Class::Unsupported => return Rounded::invalid(),
            Class::Signaling => return Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false },
            Class::Quiet | Class::Zero | Class::Infinity => return Rounded::exact(self),
            Class::Normal | Class::Denormal => {}
        }
        let denormal = if self.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
        let (exponent, significand) = self.unpack();
        let unbiased = exponent - BIAS;
        if unbiased >= 63 {
            return Rounded::exact(self).also(denormal);
        }
        let shift = u32::try_from(63 - unbiased).unwrap_or(u32::MAX);
        let (integer, inexact, up) = shift_round(significand, shift, rounding, self.negative());
        let raised = if inexact { denormal.with(Exceptions::PRECISION) } else { denormal };
        if integer == 0 {
            return Rounded { value: F80::zero(self.negative()), raised, up };
        }
        let zeros = integer.leading_zeros();
        let exponent = u16::try_from(BIAS + 63 - i32::try_from(zeros).unwrap_or(0)).unwrap_or(0);
        Rounded { value: F80::pack(self.negative(), exponent, integer << zeros), raised, up }
    }

    /// 比べる。順序の無いとき (NaN か受け付けない形) は `None`。0 の符号は区別しない。起きた例外も
    /// 返す: 受け付けない形と SNaN は無効な演算、`quiet_invalid` なら静かな NaN も無効な演算
    /// (FCOM。FUCOM は静かな NaN を許す)、非正規化数は DE。
    #[must_use]
    pub fn compare(self, other: F80, quiet_invalid: bool) -> (Option<Ordering>, Exceptions) {
        let (a, b) = (self.class(), other.class());
        let unordered = |class: Class| matches!(class, Class::Quiet | Class::Signaling | Class::Unsupported);
        if unordered(a) || unordered(b) {
            let invalid = [a, b].iter().any(|class| match class {
                Class::Unsupported | Class::Signaling => true,
                Class::Quiet => quiet_invalid,
                Class::Zero | Class::Denormal | Class::Normal | Class::Infinity => false,
            });
            return (None, if invalid { Exceptions::INVALID } else { Exceptions::NONE });
        }
        let denormal = denormal_operands(self, other);
        if a == Class::Zero && b == Class::Zero {
            return (Some(Ordering::Equal), denormal);
        }
        if self.negative() != other.negative() {
            return (Some(if self.negative() { Ordering::Less } else { Ordering::Greater }), denormal);
        }
        let magnitude = |value: F80, class: Class| match class {
            Class::Zero => (i32::MIN, 0),
            Class::Infinity => (i32::MAX, 0),
            Class::Normal | Class::Denormal | Class::Quiet | Class::Signaling | Class::Unsupported => value.unpack(),
        };
        let order = magnitude(self, a).cmp(&magnitude(other, b));
        (Some(if self.negative() { order.reverse() } else { order }), denormal)
    }

    /// IEEE の単精度 (FLD m32)。SNaN は静かにして無効な演算、非正規化数は DE。
    #[must_use]
    pub fn from_f32_bits(bits: u32) -> Rounded {
        from_ieee(u64::from(bits), 23, 8)
    }

    /// IEEE の倍精度 (FLD m64)。
    #[must_use]
    pub fn from_f64_bits(bits: u64) -> Rounded {
        from_ieee(bits, 52, 11)
    }

    /// IEEE の単精度へ丸める (FST m32)。
    #[must_use]
    pub fn to_f32_bits(self, rounding: Rounding) -> (u32, Exceptions, bool) {
        let (bits, raised, up) = to_ieee(self, 23, 8, rounding);
        (u32::try_from(bits).unwrap_or(0), raised, up)
    }

    /// IEEE の倍精度へ丸める (FST m64)。
    #[must_use]
    pub fn to_f64_bits(self, rounding: Rounding) -> (u64, Exceptions, bool) {
        to_ieee(self, 52, 11, rounding)
    }

    /// 符号つき整数から (FILD)。常に正確。
    #[must_use]
    pub fn from_i64(value: i64) -> F80 {
        if value == 0 {
            return F80::ZERO;
        }
        let magnitude = value.unsigned_abs();
        let zeros = magnitude.leading_zeros();
        let exponent = u16::try_from(BIAS + 63 - i32::try_from(zeros).unwrap_or(0)).unwrap_or(0);
        F80::pack(value < 0, exponent, magnitude << zeros)
    }

    /// `bits` ビットの符号つき整数へ丸める (FIST)。表せない値・NaN・無限大は無効な演算で、整数の
    /// 不定値 (最小の値)。
    #[must_use]
    pub fn to_int(self, bits: u32, rounding: Rounding) -> (i64, Exceptions, bool) {
        let indefinite = i64::MIN >> (64 - bits.clamp(1, 64));
        match self.class() {
            Class::Unsupported | Class::Signaling | Class::Quiet | Class::Infinity => return (indefinite, Exceptions::INVALID, false),
            Class::Zero => return (0, Exceptions::NONE, false),
            Class::Normal | Class::Denormal => {}
        }
        let denormal = if self.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
        let (exponent, significand) = self.unpack();
        let unbiased = exponent - BIAS;
        if unbiased > 63 {
            return (indefinite, denormal.with(Exceptions::INVALID), false);
        }
        let (magnitude, inexact, up) = if unbiased >= 0 {
            shift_round(significand, u32::try_from(63 - unbiased).unwrap_or(0), rounding, self.negative())
        } else {
            shift_round(significand, u32::try_from(63 - unbiased).unwrap_or(u32::MAX), rounding, self.negative())
        };
        let limit = 1u64 << (bits.clamp(1, 64) - 1);
        let fits = if self.negative() { magnitude <= limit } else { magnitude < limit };
        if !fits {
            return (indefinite, denormal.with(Exceptions::INVALID), false);
        }
        let value = if self.negative() { 0i64.wrapping_sub_unsigned(magnitude) } else { i64::try_from(magnitude).unwrap_or(0) };
        (value, if inexact { denormal.with(Exceptions::PRECISION) } else { denormal }, up)
    }
}

/// IEEE の形式 (仮数 `fraction` ビット、指数 `width` ビット) の値を 80 ビットへ (常に正確)。
fn from_ieee(bits: u64, fraction: u32, width: u32) -> Rounded {
    let negative = (bits >> (fraction + width)) & 1 != 0;
    let field = (bits >> fraction) & ((1u64 << width) - 1);
    let mantissa = bits & ((1u64 << fraction) - 1);
    let top = (1u64 << width) - 1;
    let bias = i32::try_from((1u64 << (width - 1)) - 1).unwrap_or(0);
    if field == top {
        if mantissa == 0 {
            return Rounded::exact(F80::infinity(negative));
        }
        let significand = INTEGER | (mantissa << (63 - fraction));
        let nan = F80::pack(negative, 0x7FFF, significand);
        return if nan.class() == Class::Signaling { Rounded { value: nan.quieted(), raised: Exceptions::INVALID, up: false } } else { Rounded::exact(nan) };
    }
    if field == 0 {
        if mantissa == 0 {
            return Rounded::exact(F80::zero(negative));
        }
        let zeros = mantissa.leading_zeros();
        let shift = zeros;
        let exponent = BIAS - bias + 1 - i32::try_from(shift).unwrap_or(0) + i32::try_from(63 - fraction).unwrap_or(0);
        let value = F80::pack(negative, u16::try_from(exponent).unwrap_or(0), mantissa << shift);
        return Rounded { value, raised: Exceptions::DENORMAL, up: false };
    }
    let exponent = i32::try_from(field).unwrap_or(0) - bias + BIAS;
    Rounded::exact(F80::pack(negative, u16::try_from(exponent).unwrap_or(0), INTEGER | (mantissa << (63 - fraction))))
}

/// 80 ビットの値を IEEE の形式 (仮数 `fraction` ビット、指数 `width` ビット) へ丸める
/// (SoftFloat の roundPackToF32・F64 と同じ規則、小ささは丸めた後で判定)。(ビット、例外、切り上げたか)。
fn to_ieee(value: F80, fraction: u32, width: u32, rounding: Rounding) -> (u64, Exceptions, bool) {
    let negative = value.negative();
    let sign = u64::from(negative) << (fraction + width);
    let top = (1u64 << width) - 1;
    match value.class() {
        Class::Zero => return (sign, Exceptions::NONE, false),
        Class::Infinity => return (sign | (top << fraction), Exceptions::NONE, false),
        Class::Unsupported => return ((1u64 << (fraction + width)) | (top << fraction) | (1u64 << (fraction - 1)), Exceptions::INVALID, false),
        Class::Quiet | Class::Signaling => {
            let raised = if value.class() == Class::Signaling { Exceptions::INVALID } else { Exceptions::NONE };
            let payload = (value.significand << 1) >> (64 - fraction);
            return (sign | (top << fraction) | (1u64 << (fraction - 1)) | payload, raised, false);
        }
        Class::Normal | Class::Denormal => {}
    }
    let denormal = if value.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let bias = i32::try_from((1u64 << (width - 1)) - 1).unwrap_or(0);
    let (exponent, significand) = value.unpack();
    // 目的の形式の偏った指数 (仮数の整数ビットの位置)。
    let field = exponent - BIAS + bias;
    // 仮数を、整数ビットが 62 番目のビットに来るよう縮め (SoftFloat と同じ 2 ビットの余り)、外へ出た
    // ビットを寄せる。丸めるビットは下位の (62 - fraction) ビット。
    let mut sig = jam(significand, 1);
    let round_bits_width = 62 - fraction;
    let mask = (1u64 << round_bits_width) - 1;
    let half = 1u64 << (round_bits_width - 1);
    let nearest = rounding == Rounding::Nearest;
    let increment = if nearest { half } else if rounding.away(negative) { mask } else { 0 };
    let mut raised = denormal;
    if field <= 0 {
        let tiny = field < 0 || sig.checked_add(increment).is_none_or(|sum| sum < (1u64 << 63));
        sig = jam(sig, u32::try_from(1 - field).unwrap_or(u32::MAX));
        let (rounded, inexact, up) = shift_round(sig, round_bits_width, rounding, negative);
        if inexact {
            raised = raised.with(Exceptions::PRECISION);
            if tiny {
                raised = raised.with(Exceptions::UNDERFLOW);
            }
        }
        // 繰り上がって最小の正規化数になれば、指数の欄が 1 になる (足すだけで表せる)。
        return (sign | rounded, raised, up);
    }
    let top_field = i32::try_from(top).unwrap_or(0);
    if field >= top_field - 1 && (field > top_field - 1 || sig.checked_add(increment).is_none_or(|sum| sum >= (1u64 << 63))) {
        raised = raised.with(Exceptions::OVERFLOW).with(Exceptions::PRECISION);
        return if nearest || rounding.away(negative) {
            (sign | (top << fraction), raised, true)
        } else {
            (sign | ((top << fraction) - 1), raised, false)
        };
    }
    let (rounded, inexact, up) = shift_round(sig, round_bits_width, rounding, negative);
    if inexact {
        raised = raised.with(Exceptions::PRECISION);
    }
    // rounded は整数ビットを含む (繰り上がれば次の指数): 指数の欄へ (field - 1) を足すと整数ビットが
    // 欄の 1 を足す。
    let packed = (u64::try_from(field - 1).unwrap_or(0) << fraction).wrapping_add(rounded);
    (sign | packed, raised, up)
}
