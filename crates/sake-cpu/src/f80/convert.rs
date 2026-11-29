//! 80 ビットの値と、整数・IEEE の単精度と倍精度の間の変換、整数への丸め、比較。

use core::cmp::Ordering;

use super::{BIAS, Class, Exceptions, F80, INTEGER, Integer, Rounded, Rounding, denormal_operands, jam, shift_round};

impl F80 {
    /// 整数への丸め (FRNDINT)。結果は 80 ビットの値。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: IEEE の単精度 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    pub fn from_f32_bits(bits: u32) -> Rounded {
        from_ieee(u64::from(bits), &SINGLE)
    }

    /// IEEE の倍精度 (FLD m64)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: IEEE の倍精度 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE @test(conversions) @test(f64_round_trips)
    #[must_use]
    pub fn from_f64_bits(bits: u64) -> Rounded {
        from_ieee(bits, &DOUBLE)
    }

    /// IEEE の単精度へ丸める (FST m32)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 方向 `rounding` で IEEE の単精度へ正しく丸めたビット、起きた例外、切り上げたか @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
    pub fn to_f32_bits(self, rounding: Rounding) -> (u32, Exceptions, bool) {
        let (bits, raised, up) = to_ieee(self, &SINGLE, rounding);
        (u32::try_from(bits).unwrap_or(0), raised, up)
    }

    /// IEEE の倍精度へ丸める (FST m64)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 方向 `rounding` で IEEE の倍精度へ正しく丸めたビット、起きた例外、切り上げたか @test(conversions) @test(f64_round_trips)
    #[must_use]
    pub fn to_f64_bits(self, rounding: Rounding) -> (u64, Exceptions, bool) {
        to_ieee(self, &DOUBLE, rounding)
    }

    /// 符号つき整数から (FILD)。常に正確。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `value` と等しい 80 ビットの値 (常に正確。0 は +0) @test(conversions) @kani(f80_conversions_never_panic)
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

    /// 符号つき整数 `integer` へ丸める (FIST)。表せない値・NaN・無限大は無効な演算で、整数の
    /// 不定値 (最小の値)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 方向 `rounding` で幅 `integer` の符号つき整数へ丸めた値、起きた例外、切り上げたか。表せない値・NaN・無限大・受け付けない形は無効な演算で、整数の不定値 (幅の最小の値) @test(conversions) @kani(f80_conversions_never_panic)
    #[must_use]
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

/// IEEE の形式。値は全て定数 (形から計算する引き算を実行時に持たない)。
struct Format {
    /// 仮数のビット数。
    fraction: u32,
    /// 符号のビットの位置 (仮数と指数のビット数の和)。
    sign: u32,
    /// 指数の欄の最大 (全て 1)。
    top: u64,
    /// 指数の偏り。
    bias: i32,
    /// 仮数の欄の全て 1。
    mantissa: u64,
    /// 静かな NaN のビット (仮数の最上位)。
    quiet: u64,
    /// 仮数を 80 ビットの仮数の整数ビットの下へ揃えるずらし (63 - 仮数のビット数)。
    widen: u32,
    /// 80 ビットの仮数から NaN の内容を取るずらし (64 - 仮数のビット数)。
    payload: u32,
    /// 整数ビットを 62 番目に置いた仮数で、丸めるビットの数 (62 - 仮数のビット数)。
    round: u32,
    /// 丸めるビットの半分 (1 << (round - 1))。
    half: u64,
    /// 丸めるビットの全て 1。
    below: u64,
    /// 最大の有限の値の指数と仮数の欄 ((top << fraction) - 1)。
    largest: u64,
}

/// 単精度。
const SINGLE: Format = Format {
    fraction: 23,
    sign: 31,
    top: 0xFF,
    bias: 127,
    mantissa: 0x7F_FFFF,
    quiet: 1 << 22,
    widen: 40,
    payload: 41,
    round: 39,
    half: 1 << 38,
    below: (1 << 39) - 1,
    largest: 0x7F7F_FFFF,
};

/// 倍精度。
const DOUBLE: Format = Format {
    fraction: 52,
    sign: 63,
    top: 0x7FF,
    bias: 1023,
    mantissa: 0xF_FFFF_FFFF_FFFF,
    quiet: 1 << 51,
    widen: 11,
    payload: 12,
    round: 10,
    half: 1 << 9,
    below: (1 << 10) - 1,
    largest: 0x7FEF_FFFF_FFFF_FFFF,
};

/// 形の定数が、仮数と指数 (`width` ビット) のビット数から決まる値と合う (コンパイルのときにだけ
/// 評価する。桁あふれは比べる値を変え、比べ方が失敗する)。
///
/// # 契約
/// - 前: なし
/// - 後: 形 `format` の定数が、仮数と指数 (`width` ビット) のビット数から決まる値と全て合うとき `true`
const fn consistent(format: &Format, width: u32) -> bool {
    format.sign == format.fraction.wrapping_add(width)
        && format.top == (1u64 << width).wrapping_sub(1)
        && format.bias > 0
        && format.bias.unsigned_abs() == (1u32 << width.wrapping_sub(1)).wrapping_sub(1)
        && format.mantissa == (1u64 << format.fraction).wrapping_sub(1)
        && format.quiet == 1u64 << format.fraction.wrapping_sub(1)
        && format.widen == 63u32.wrapping_sub(format.fraction)
        && format.payload == 64u32.wrapping_sub(format.fraction)
        && format.round == 62u32.wrapping_sub(format.fraction)
        && format.half == 1u64 << format.round.wrapping_sub(1)
        && format.below == (1u64 << format.round).wrapping_sub(1)
        && format.largest == (format.top << format.fraction).wrapping_sub(1)
}

const _: () = assert!(consistent(&SINGLE, 8) && consistent(&DOUBLE, 11));

/// IEEE の形式 `format` の値を 80 ビットへ (常に正確)。
///
/// # 契約
/// - 前: なし
/// - 後: 形 `format` の IEEE の値 `bits` と等しい 80 ビットの値 (常に正確)。SNaN は静かにして無効な演算、非正規化数は DE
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
        let exponent = BIAS - format.bias + 1 - i32::try_from(shift).unwrap_or(0) + widen;
        let value = F80::pack(negative, u16::try_from(exponent).unwrap_or(0), mantissa << shift);
        return Rounded { value, raised: Exceptions::DENORMAL, up: false, wrapped: None };
    }
    let exponent = i32::try_from(field).unwrap_or(0) - format.bias + BIAS;
    Rounded::exact(F80::pack(negative, u16::try_from(exponent).unwrap_or(0), INTEGER | (mantissa << format.widen)))
}

/// 80 ビットの値を IEEE の形式 `format` へ丸める (SoftFloat の roundPackToF32・F64 と同じ規則、小ささは
/// 丸めた後で判定)。(ビット、例外、切り上げたか)。
///
/// # 契約
/// - 前: なし
/// - 後: `value` を形 `format` へ方向 `rounding` で正しく丸めたビット、起きた例外、切り上げたか (小ささは丸めた後で判定)。NaN の内容は上位のビットを残す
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
    // 目的の形式の偏った指数 (仮数の整数ビットの位置)。
    let field = exponent - BIAS + format.bias;
    // 仮数を、整数ビットが 62 番目のビットに来るよう縮め (SoftFloat と同じ 2 ビットの余り)、外へ出た
    // ビットを寄せる。丸めるビットは下位の format.round ビット。
    let mut sig = jam(significand, 1);
    let nearest = rounding == Rounding::Nearest;
    let increment = if nearest { format.half } else if rounding.away(negative) { format.below } else { 0 };
    let mut raised = denormal;
    if field <= 0 {
        let tiny = field < 0 || sig.checked_add(increment).is_none_or(|sum| sum < (1u64 << 63));
        sig = jam(sig, u32::try_from(1 - field).unwrap_or(u32::MAX));
        let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
        if inexact {
            raised = raised.with(Exceptions::PRECISION);
            if tiny {
                raised = raised.with(Exceptions::UNDERFLOW);
            }
        }
        // 繰り上がって最小の正規化数になれば、指数の欄が 1 になる (足すだけで表せる)。
        return (sign | rounded, raised, up);
    }
    let last = i32::try_from(format.top).unwrap_or(0) - 1;
    if field >= last && (field > last || sig.checked_add(increment).is_none_or(|sum| sum >= (1u64 << 63))) {
        raised = raised.with(Exceptions::OVERFLOW).with(Exceptions::PRECISION);
        return if nearest || rounding.away(negative) { (sign | infinity, raised, true) } else { (sign | format.largest, raised, false) };
    }
    let (rounded, inexact, up) = shift_round(sig, format.round, rounding, negative);
    if inexact {
        raised = raised.with(Exceptions::PRECISION);
    }
    // rounded は整数ビットを含む (繰り上がれば次の指数): 指数の欄へ (field - 1) を足すと整数ビットが
    // 欄の 1 を足す。
    let packed = (u64::try_from(field - 1).unwrap_or(0) << format.fraction).wrapping_add(rounded);
    (sign | packed, raised, up)
}
