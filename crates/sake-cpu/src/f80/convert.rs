//! 80 ビットの値と、整数・IEEE の単精度と倍精度の間の変換、整数への丸め、比較。

use core::cmp::Ordering;

use super::{BIAS, Class, Exceptions, F80, INTEGER, Integer, Rounded, Rounding, denormal_operands, shift_round};
use crate::ieee::{DOUBLE, Format, SINGLE, round_to};

impl F80 {
    /// 整数への丸め (FRNDINT)。結果は 80 ビットの値。
    ///
    /// # 契約
    /// - 後: 方向 `rounding` で整数へ丸めた 80 ビットの値 (FRNDINT)、起きた例外、切り上げたか。NaN・無限大・0 はそのまま (SNaN は静かにして無効な演算) @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    pub fn round_int(self, rounding: Rounding) -> Rounded {
        match self.class() {
            Class::Unsupported => return Rounded::invalid(),
            Class::Signaling => return Rounded { value: self.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None },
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
            return Rounded { value: F80::zero(self.negative()), raised, up, wrapped: None };
        }
        let zeros = integer.leading_zeros();
        let exponent = u16::try_from(BIAS + 63 - i32::try_from(zeros).unwrap_or(0)).unwrap_or(0);
        Rounded { value: F80::pack(self.negative(), exponent, integer << zeros), raised, up, wrapped: None }
    }

    /// 比べる。順序の無いとき (NaN か受け付けない形) は `None`。0 の符号は区別しない。起きた例外も
    /// 返す: 受け付けない形と SNaN は無効な演算、`quiet_invalid` なら静かな NaN も無効な演算
    /// (FCOM。FUCOM は静かな NaN を許す)、非正規化数は DE。
    ///
    /// # 契約
    /// - 後: 順序 (NaN か受け付けない形があれば `None`、0 の符号は区別しない) と起きた例外: 受け付けない形と SNaN は無効な演算、`quiet_invalid` なら静かな NaN も無効な演算、非正規化数は DE @test(compares)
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
    ///
    /// # 契約
    /// - 後: IEEE の単精度 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びからの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(u32) -> Rounded)]
    pub fn from_f32_bits(bits: u32) -> Rounded {
        from_ieee(u64::from(bits), &SINGLE)
    }

    /// IEEE の倍精度 (FLD m64)。
    ///
    /// # 契約
    /// - 後: IEEE の倍精度 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE @test(conversions) @test(f64_round_trips)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びからの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(u64) -> Rounded)]
    pub fn from_f64_bits(bits: u64) -> Rounded {
        from_ieee(bits, &DOUBLE)
    }

    /// IEEE の単精度へ丸める (FST m32)。
    ///
    /// # 契約
    /// - 後: 方向 `rounding` で IEEE の単精度へ正しく丸めたビット、起きた例外、切り上げたか @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びへの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, Rounding) -> (u32, Exceptions, bool))]
    pub fn to_f32_bits(self, rounding: Rounding) -> (u32, Exceptions, bool) {
        let (bits, raised, up) = to_ieee(self, &SINGLE, rounding);
        (u32::try_from(bits).unwrap_or(0), raised, up)
    }

    /// IEEE の倍精度へ丸める (FST m64)。
    ///
    /// # 契約
    /// - 後: 方向 `rounding` で IEEE の倍精度へ正しく丸めたビット、起きた例外、切り上げたか @test(conversions) @test(f64_round_trips)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びへの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, Rounding) -> (u64, Exceptions, bool))]
    pub fn to_f64_bits(self, rounding: Rounding) -> (u64, Exceptions, bool) {
        to_ieee(self, &DOUBLE, rounding)
    }

    /// FST m32: 制御語 `control` の丸めで単精度にしたビット、起きる例外、切り上げたか。
    ///
    /// # 契約
    /// - 後: [`F80::to_f32_bits`] の値と、[`Exceptions::storing`] の例外 @test(x87_unmasked_exceptions_match_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びへの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, u16) -> (u32, Exceptions, bool))]
    pub fn store_f32(self, control: u16) -> (u32, Exceptions, bool) {
        let (bits, raised, up) = self.to_f32_bits(Rounding::from_control(control));
        (bits, raised.storing(bits & 0x7FFF_FFFF != 0 && bits & 0x7F80_0000 == 0, control), up)
    }

    /// FST m64: 制御語 `control` の丸めで倍精度にしたビット、起きる例外、切り上げたか。
    ///
    /// # 契約
    /// - 後: [`F80::to_f64_bits`] の値と、[`Exceptions::storing`] の例外 @test(x87_unmasked_exceptions_match_the_real_cpu)
    #[must_use]
    ///
    /// 篩型で絞らない: ビットの並びへの変換はビット演算で、値は篩型に載らない
    #[flux_rs::spec(fn(Self, u16) -> (u64, Exceptions, bool))]
    pub fn store_f64(self, control: u16) -> (u64, Exceptions, bool) {
        let (bits, raised, up) = self.to_f64_bits(Rounding::from_control(control));
        (bits, raised.storing(bits << 1 != 0 && bits & 0x7FF0_0000_0000_0000 == 0, control), up)
    }

    /// 符号つき整数から (FILD)。常に正確。
    ///
    /// # 契約
    /// - 後: `value` と等しい 80 ビットの値 (常に正確。0 は +0) @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数からの変換はビットの並べ替えで、値は篩型に載らない
    #[flux_rs::spec(fn(i64) -> F80)]
    pub fn from_i64(value: i64) -> F80 {
        if value == 0 {
            return F80::ZERO;
        }
        let magnitude = value.unsigned_abs();
        let zeros = magnitude.leading_zeros();
        let exponent = u16::try_from(BIAS + 63 - i32::try_from(zeros).unwrap_or(0)).unwrap_or(0);
        F80::pack(value < 0, exponent, magnitude << zeros)
    }

    /// 符号つき整数 `integer` へ丸める (FIST)。表せない値・NaN・無限大は無効な演算で、整数の
    /// 不定値 (最小の値)。
    ///
    /// # 契約
    /// - 後: 方向 `rounding` で幅 `integer` の符号つき整数へ丸めた値、起きた例外、切り上げたか。表せない値・NaN・無限大・受け付けない形は無効な演算で、整数の不定値 (幅の最小の値) @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    ///
    /// 篩型で絞らない: 整数への変換はビットの並べ替えと丸めで、値は篩型に載らない
    #[flux_rs::spec(fn(Self, Integer, Rounding) -> (i64, Exceptions, bool))]
    pub fn to_int(self, integer: Integer, rounding: Rounding) -> (i64, Exceptions, bool) {
        let (indefinite, limit) = integer.range();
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
        let fits = if self.negative() { magnitude <= limit } else { magnitude < limit };
        if !fits {
            return (indefinite, denormal.with(Exceptions::INVALID), false);
        }
        let value = if self.negative() { 0i64.wrapping_sub_unsigned(magnitude) } else { i64::try_from(magnitude).unwrap_or(0) };
        (value, if inexact { denormal.with(Exceptions::PRECISION) } else { denormal }, up)
    }
}


/// IEEE の形式 `format` の値を 80 ビットへ (常に正確)。
///
/// # 契約
/// - 後: 形 `format` の IEEE の値 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE
///
/// 篩型で絞らない: ビットの並びからの変換はビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(u64, &Format) -> Rounded)]
fn from_ieee(bits: u64, format: &Format) -> Rounded {
    let negative = (bits >> format.sign) & 1 != 0;
    let field = (bits >> format.fraction) & format.top;
    let mantissa = bits & format.mantissa;
    if field == format.top {
        if mantissa == 0 {
            return Rounded::exact(F80::infinity(negative));
        }
        let significand = INTEGER | (mantissa << format.widen);
        let nan = F80::pack(negative, 0x7FFF, significand);
        return if nan.class() == Class::Signaling { Rounded { value: nan.quieted(), raised: Exceptions::INVALID, up: false, wrapped: None } } else { Rounded::exact(nan) };
    }
    let widen = i32::try_from(format.widen).unwrap_or(0);
    if field == 0 {
        if mantissa == 0 {
            return Rounded::exact(F80::zero(negative));
        }
        let shift = mantissa.leading_zeros();
        let exponent = BIAS.wrapping_sub(format.bias).wrapping_add(1).wrapping_sub(crate::count_to_i32(shift)).wrapping_add(widen);
        let value = F80::pack(negative, u16::try_from(exponent).unwrap_or(0), mantissa << shift);
        return Rounded { value, raised: Exceptions::DENORMAL, up: false, wrapped: None };
    }
    let exponent = i32::try_from(field).unwrap_or(0).wrapping_sub(format.bias).wrapping_add(BIAS);
    Rounded::exact(F80::pack(negative, u16::try_from(exponent).unwrap_or(0), INTEGER | (mantissa << format.widen)))
}

/// 80 ビットの値を IEEE の形式 `format` へ丸める (SoftFloat の roundPackToF32・F64 と同じ規則、小ささは
/// 丸めた後で判定)。(ビット、例外、切り上げたか)。
///
/// # 契約
/// - 後: `value` を形 `format` へ方向 `rounding` で正しく丸めたビット、起きた例外、切り上げたか (小ささは丸めた後で判定)。NaN の内容は上位のビットを残す
///
/// 篩型で絞らない: ビットの並びへの変換はビット演算で、値は篩型に載らない
#[flux_rs::spec(fn(F80, &Format, Rounding) -> (u64, Exceptions, bool))]
fn to_ieee(value: F80, format: &Format, rounding: Rounding) -> (u64, Exceptions, bool) {
    let negative = value.negative();
    let sign = u64::from(negative) << format.sign;
    let infinity = format.top << format.fraction;
    match value.class() {
        Class::Zero => return (sign, Exceptions::NONE, false),
        Class::Infinity => return (sign | infinity, Exceptions::NONE, false),
        Class::Unsupported => return ((1u64 << format.sign) | infinity | format.quiet, Exceptions::INVALID, false),
        Class::Quiet | Class::Signaling => {
            let raised = if value.class() == Class::Signaling { Exceptions::INVALID } else { Exceptions::NONE };
            let payload = (value.significand << 1) >> format.payload;
            return (sign | infinity | format.quiet | payload, raised, false);
        }
        Class::Normal | Class::Denormal => {}
    }
    let denormal = if value.class() == Class::Denormal { Exceptions::DENORMAL } else { Exceptions::NONE };
    let (exponent, significand) = value.unpack();
    let rounded = round_to(format, negative, exponent.wrapping_sub(BIAS).wrapping_add(format.bias), significand, rounding);
    (rounded.bits, rounded.raised.with(denormal), rounded.up)
}
