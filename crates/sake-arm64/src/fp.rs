//! 浮動小数点の算術を、Arm の規則でソフトウェアで正しく丸める。
//!
//! 丸めの方向・非正規化数を 0 にするか・既定の NaN だけを返すかは FPCR ([`Control`]) が決め、起きた例外は
//! FPSR ([`Status`]) に積もる。例外で命令が止まることは無い (止める機能を持たない CPU である)。
//! 小ささは丸める前に判定する。NaN は、信号を出す NaN を先に、同じ種類なら先のオペランドを選んで静かにする。
//!
//! 値は、整数の仮数と 2 の指数の組 ([`Value`]) として正確に計算し、最後に一度だけ丸める ([`round`])。

use crate::bits::{low32, low64, ones, wide, wide128};

mod arith;
mod convert;
mod estimate;

pub use self::arith::{Extreme, add, compare, divide, extreme, multiply, multiply_add, multiply_extended, root, step_reciprocal, step_root};
pub use self::convert::{Fixed, convert, from_fixed, round_to_integral, to_fixed};
pub use self::estimate::{estimate_reciprocal, estimate_root, exponent_reciprocal, integer_reciprocal, integer_root};

/// 値の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// 半精度 (16 ビット)。
    Half,
    /// 単精度 (32 ビット)。
    Single,
    /// 倍精度 (64 ビット)。
    Double,
}

impl Precision {
    /// 仮数の欄のビット数。
    ///
    /// # 契約
    /// - 後: 10・23・52 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> u32{v: 10 <= v && v <= 52})]
    #[must_use]
    pub const fn fraction(self) -> u32 {
        match self {
            Precision::Half => 10,
            Precision::Single => 23,
            Precision::Double => 52,
        }
    }

    /// 全体のビット数。
    ///
    /// # 契約
    /// - 後: 16・32・64 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> u32{v: 16 <= v && v <= 64})]
    #[must_use]
    pub const fn bits(self) -> u32 {
        match self {
            Precision::Half => 16,
            Precision::Single => 32,
            Precision::Double => 64,
        }
    }

    /// 指数の欄の偏り。
    ///
    /// # 契約
    /// - 後: 15・127・1023 のどれか @flux @test(the_formats_match_the_host)
    #[flux_rs::spec(fn(Self) -> i32{v: 15 <= v && v <= 1023})]
    const fn bias(self) -> i32 {
        match self {
            Precision::Half => 15,
            Precision::Single => 127,
            Precision::Double => 1023,
        }
    }

    /// 指数の欄の最大 (全て 1)。
    ///
    /// # 契約
    /// - 後: 31・255・2047 のどれか @test(the_formats_match_the_host)
    ///
    /// 篩型で絞らない: 欄の値と比べるだけのビットの並び
    #[flux_rs::spec(fn(Self) -> u64)]
    const fn top(self) -> u64 {
        match self {
            Precision::Half => 0x1F,
            Precision::Single => 0xFF,
            Precision::Double => 0x7FF,
        }
    }

    /// 符号のビット。
    ///
    /// # 契約
    /// - 後: 最上位のビットだけが 1 の値 @test(the_formats_match_the_host)
    ///
    /// 篩型で絞らない: ビットの印で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    #[must_use]
    pub const fn sign(self) -> u64 {
        1u64.wrapping_shl(self.bits().wrapping_sub(1))
    }

    /// 静かな NaN の印 (仮数の欄の最上位のビット)。
    ///
    /// # 契約
    /// - 後: 仮数の欄の最上位のビットだけが 1 の値 @test(the_formats_match_the_host)
    ///
    /// 篩型で絞らない: ビットの印で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    const fn quiet(self) -> u64 {
        1u64.wrapping_shl(self.fraction().wrapping_sub(1))
    }

    /// 0。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の 0 のビット @test(special_values_follow_the_rules_of_arm)
    ///
    /// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
    #[flux_rs::spec(fn(Self, bool) -> u64)]
    const fn zero(self, negative: bool) -> u64 {
        if negative { self.sign() } else { 0 }
    }

    /// 無限大。
    ///
    /// # 契約
    /// - 後: 符号 `negative` の無限大のビット @test(special_values_follow_the_rules_of_arm)
    ///
    /// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
    #[flux_rs::spec(fn(Self, bool) -> u64)]
    const fn infinity(self, negative: bool) -> u64 {
        self.zero(negative) | self.top().wrapping_shl(self.fraction())
    }

    /// 既定の NaN (符号は正で、静かな NaN の印だけが立つ)。
    ///
    /// # 契約
    /// - 後: 既定の NaN のビット @test(special_values_follow_the_rules_of_arm)
    ///
    /// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    const fn default_nan(self) -> u64 {
        self.infinity(false) | self.quiet()
    }
}

/// 丸め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    /// 最も近い値。中央なら偶数。
    Nearest,
    /// 正の無限大へ。
    Up,
    /// 負の無限大へ。
    Down,
    /// 0 へ。
    Zero,
    /// 最も近い値。中央なら 0 から遠い側 (整数へ丸める命令だけが使う)。
    Away,
    /// 割り切れなければ、0 へ丸めて最下位のビットを 1 にする (FCVTXN だけが使う)。
    Odd,
}

/// 浮動小数点の動きを決めるレジスタ (FPCR)。例外で止める欄はこの CPU に無く、書いても残らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    /// 丸め方。
    pub rounding: Rounding,
    /// 単精度と倍精度の非正規化数を 0 として扱う (FZ)。
    pub flush: bool,
    /// NaN の答えを全て既定の NaN にする (DN)。
    pub default_nan: bool,
    /// 半精度を、無限大と NaN の無い形式で読み書きする (AHP)。
    pub alternative_half: bool,
}

impl Control {
    /// 始めの値 (最も近い値へ丸め、他は全て切ってある)。
    pub const START: Control = Control { rounding: Rounding::Nearest, flush: false, default_nan: false, alternative_half: false };

    /// レジスタへ `value` を書いた後の値。
    ///
    /// # 契約
    /// - 後: AHP (ビット 26)・DN (25)・FZ (24)・RMode (23 と 22) の値 (他のビットは読まない) @test(the_control_register_keeps_only_its_fields)
    ///
    /// 篩型で絞らない: レジスタへ書く値はどの 64 ビットも受け取る
    #[flux_rs::spec(fn(u64) -> Self)]
    #[must_use]
    pub const fn from_register(value: u64) -> Control {
        Control {
            rounding: match value.wrapping_shr(22) % 4 {
                0 => Rounding::Nearest,
                1 => Rounding::Up,
                2 => Rounding::Down,
                _ => Rounding::Zero,
            },
            flush: value.wrapping_shr(24) & 1 == 1,
            default_nan: value.wrapping_shr(25) & 1 == 1,
            alternative_half: value.wrapping_shr(26) & 1 == 1,
        }
    }

    /// レジスタの値。
    ///
    /// # 契約
    /// - 後: 欄を並べた値 (他のビットは 0) @test(the_control_register_keeps_only_its_fields)
    ///
    /// 篩型で絞らない: ビットの組で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    #[must_use]
    pub const fn register(self) -> u64 {
        let rounding = match self.rounding {
            Rounding::Nearest | Rounding::Away | Rounding::Odd => 0,
            Rounding::Up => 1 << 22,
            Rounding::Down => 2 << 22,
            Rounding::Zero => 3 << 22,
        };
        rounding
            | (if self.flush { 1 << 24 } else { 0 })
            | (if self.default_nan { 1 << 25 } else { 0 })
            | (if self.alternative_half { 1 << 26 } else { 0 })
    }
}

/// 起きた例外の積み重ね (FPSR)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status(u32);

impl Status {
    /// 何も起きていない。
    pub const CLEAR: Status = Status(0);
    /// 無効な演算 (IOC)。
    pub const INVALID: Status = Status(1);
    /// 0 による除算 (DZC)。
    pub const DIVIDE: Status = Status(1 << 1);
    /// 上位桁あふれ (OFC)。
    pub const OVERFLOW: Status = Status(1 << 2);
    /// 下位桁あふれ (UFC)。
    pub const UNDERFLOW: Status = Status(1 << 3);
    /// 不正確 (IXC)。
    pub const INEXACT: Status = Status(1 << 4);
    /// 非正規化数のオペランドを 0 にした (IDC)。
    pub const DENORMAL: Status = Status(1 << 7);
    /// 整数の飽和 (QC)。
    pub const SATURATED: Status = Status(1 << 27);
    /// 書いて残るビット。
    const KEPT: u64 = 0x0800_009F;

    /// レジスタへ `value` を書いた後の値。
    ///
    /// # 契約
    /// - 後: QC と例外の欄の値 (他のビットは 0) @test(the_status_register_keeps_only_its_fields)
    ///
    /// 篩型で絞らない: レジスタへ書く値はどの 64 ビットも受け取る
    #[flux_rs::spec(fn(u64) -> Self)]
    #[must_use]
    pub const fn from_register(value: u64) -> Status {
        Status(low32(value & Self::KEPT))
    }

    /// レジスタの値。
    ///
    /// # 契約
    /// - 後: 欄を並べた値 @test(the_status_register_keeps_only_its_fields)
    ///
    /// 篩型で絞らない: ビットの組で、大きさとしては使わない
    #[flux_rs::spec(fn(Self) -> u64)]
    #[must_use]
    pub const fn register(self) -> u64 {
        wide(self.0)
    }

    /// `other` を積む。
    ///
    /// # 契約
    /// - 後: 前から立っていたものと `other` の全て @test(the_status_register_keeps_only_its_fields)
    /// - 変える: self
    #[flux_rs::spec(fn(&mut Self, Self))]
    pub const fn raise(&mut self, other: Status) {
        self.0 |= other.0;
    }
}

/// 計算の環境: 動きの決め方と、起きた例外。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Env {
    /// 動きの決め方。
    pub control: Control,
    /// 起きた例外。
    pub status: Status,
}

/// 値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 0 (0 として読んだ非正規化数を含む)。
    Zero,
    /// 0 でない有限の値。
    Finite,
    /// 無限大。
    Infinity,
    /// 静かな NaN。
    Quiet,
    /// 信号を出す NaN。
    Signaling,
}

/// 読んだオペランド。有限なら値は `significand` × 2^`exponent` で、他の種類の `significand` は 0。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Operand {
    kind: Kind,
    bits: u64,
    value: Value,
}

/// 正確な有限の値: ±`significand` × 2^`exponent`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Value {
    negative: bool,
    exponent: i32,
    significand: u128,
}

impl Operand {
    /// NaN か。
    ///
    /// # 契約
    /// - 後: 静かな NaN か信号を出す NaN なら `true` @test(special_values_follow_the_rules_of_arm)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn is_nan(&self) -> bool {
        matches!(self.kind, Kind::Quiet | Kind::Signaling)
    }

    /// 無限大か。
    ///
    /// # 契約
    /// - 後: 無限大なら `true` @test(special_values_follow_the_rules_of_arm)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn is_infinite(&self) -> bool {
        matches!(self.kind, Kind::Infinity)
    }

    /// 0 か。
    ///
    /// # 契約
    /// - 後: 0 なら `true` @test(special_values_follow_the_rules_of_arm)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn is_zero(&self) -> bool {
        matches!(self.kind, Kind::Zero)
    }
}

/// 形式 `precision` のビット `bits` を読む。半精度は形式の変換だけが読む。
///
/// # 契約
/// - 後: 種類と正確な値。FZ なら単精度と倍精度の非正規化数は 0 で、IDC が積もる @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> Operand)]
const fn unpack(precision: Precision, bits: u64, env: &mut Env) -> Operand {
    let fraction = precision.fraction();
    let negative = bits & precision.sign() != 0;
    let field = bits.wrapping_shr(fraction) & precision.top();
    let mantissa = bits & ones(fraction);
    let half = matches!(precision, Precision::Half);
    let lowest = 1i32.wrapping_sub(precision.bias()).wrapping_sub(fraction.cast_signed());
    let (kind, exponent, significand) = if field == 0 {
        if mantissa == 0 {
            (Kind::Zero, lowest, 0)
        } else if env.control.flush && !half {
            env.status.raise(Status::DENORMAL);
            (Kind::Zero, lowest, 0)
        } else {
            (Kind::Finite, lowest, mantissa)
        }
    } else if field == precision.top() && !(half && env.control.alternative_half) {
        if mantissa == 0 {
            (Kind::Infinity, 0, 0)
        } else if mantissa & precision.quiet() != 0 {
            (Kind::Quiet, 0, 0)
        } else {
            (Kind::Signaling, 0, 0)
        }
    } else {
        let exponent = lowest.wrapping_add(low32(field).cast_signed()).wrapping_sub(1);
        (Kind::Finite, exponent, mantissa | 1u64.wrapping_shl(fraction))
    };
    Operand { kind, bits, value: Value { negative, exponent, significand: wide128(significand) } }
}

/// オペランドのどれかが NaN なら、その答え。
///
/// # 契約
/// - 拒む: NaN が無ければ `None`
/// - 後: 信号を出す NaN のうち最初のもの、無ければ最初の静かな NaN を静かにしたもの (DN なら既定の NaN)。信号を出す NaN なら IOC が積もる @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, &[Operand], &mut Env) -> Option<u64>)]
fn nans(precision: Precision, operands: &[Operand], env: &mut Env) -> Option<u64> {
    let signaling = operands.iter().find(|operand| operand.kind == Kind::Signaling);
    if signaling.is_some() {
        env.status.raise(Status::INVALID);
    }
    let chosen = signaling.or_else(|| operands.iter().find(|operand| operand.kind == Kind::Quiet))?;
    Some(if env.control.default_nan { precision.default_nan() } else { chosen.bits | precision.quiet() })
}

/// 二つのオペランドを読む。
///
/// # 契約
/// - 拒む: どちらかが NaN なら、答えの NaN
/// - 後: NaN でない二つの値 @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
/// - 失敗: 変えうる env — 答えが NaN に決まっただけで、信号を出す NaN の IOC は積もる
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, u64, &mut Env) -> Result<(Operand, Operand), u64>)]
fn numbers(precision: Precision, a: u64, b: u64, env: &mut Env) -> Result<(Operand, Operand), u64> {
    let (x, y) = (unpack(precision, a, env), unpack(precision, b, env));
    nans(precision, &[x, y], env).map_or(Ok((x, y)), Err)
}

/// 0 が同じ 0 になる演算の、オペランドを読む。
///
/// # 契約
/// - 拒む: NaN か 0 なら、答えの NaN か同じ符号の 0
/// - 後: NaN でも 0 でもない値 @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
/// - 失敗: 変えうる env — 答えが決まっただけで、信号を出す NaN の IOC と、0 とみなした非正規化数の IDC は積もる
///
/// 篩型で絞らない: 値はビットの並びで、どの値も受け取る
#[flux_rs::spec(fn(Precision, u64, &mut Env) -> Result<Operand, u64>)]
fn nonzero(precision: Precision, bits: u64, env: &mut Env) -> Result<Operand, u64> {
    let x = unpack(precision, bits, env);
    match nans(precision, &[x], env) {
        Some(nan) => Err(nan),
        None if x.is_zero() => Err(precision.zero(x.value.negative)),
        None => Ok(x),
    }
}

/// 無効な演算の答え。
///
/// # 契約
/// - 後: 既定の NaN。IOC が積もる @test(special_values_follow_the_rules_of_arm)
/// - 変える: env
///
/// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
#[flux_rs::spec(fn(Precision, &mut Env) -> u64)]
const fn invalid(precision: Precision, env: &mut Env) -> u64 {
    env.status.raise(Status::INVALID);
    precision.default_nan()
}

/// 仮数 `significand` の下位 `drop` ビットを丸めて落とす。
///
/// # 契約
/// - 後: 丸めた整数と、割り切れなかったか @test(integers_round_in_every_direction)
///
/// 篩型で絞らない: 値はビットの並びで、128 より多くも落とせる
#[flux_rs::spec(fn(u128, u32, Rounding, bool) -> (u128, bool))]
const fn drop_bits(significand: u128, drop: u32, rounding: Rounding, negative: bool) -> (u128, bool) {
    let kept = match significand.checked_shr(drop) {
        Some(kept) => kept,
        None => 0,
    };
    let rest = match u128::MAX.checked_shl(drop) {
        Some(above) => significand & !above,
        None => significand,
    };
    // 落とすビットの最上位と、それより下。
    let (half, below) = match drop.checked_sub(1) {
        Some(top) => match 1u128.checked_shl(top) {
            Some(bit) => (rest & bit != 0, rest & !bit != 0),
            None => (false, rest != 0),
        },
        None => (false, false),
    };
    let inexact = half || below;
    let up = match rounding {
        Rounding::Nearest => half && (below || kept & 1 == 1),
        Rounding::Away => half,
        Rounding::Up => inexact && !negative,
        Rounding::Down => inexact && negative,
        Rounding::Zero => false,
        Rounding::Odd => inexact && kept & 1 == 0,
    };
    (if up { kept.wrapping_add(1) } else { kept }, inexact)
}

/// 0 でない正確な値を形式 `precision` へ丸める。
///
/// # 契約
/// - 前: `value.significand` は 0 でない @caller
/// - 後: 正しく丸めた値のビット。上位桁あふれ・下位桁あふれ・不正確が積もる。FZ なら、丸める前に小さすぎる単精度と倍精度は 0 @test(arithmetic_matches_the_host)
/// - 変える: env
///
/// 篩型で絞らない: 値はビットの並びで、どの値もありうる
#[flux_rs::spec(fn(Precision, Value, Rounding, &mut Env) -> u64)]
const fn round(precision: Precision, value: Value, rounding: Rounding, env: &mut Env) -> u64 {
    let Value { negative, exponent, significand } = value;
    let sign = precision.zero(negative);
    let fraction = precision.fraction();
    let half = matches!(precision, Precision::Half);
    let lead = significand.leading_zeros();
    // 最上位のビットの重みと、正規化数の最小の指数。
    let weight = exponent.wrapping_add(127).wrapping_sub(lead.cast_signed());
    let least = 1i32.wrapping_sub(precision.bias());
    if weight < least && env.control.flush && !half {
        env.status.raise(Status::UNDERFLOW);
        return sign;
    }
    let short = if weight < least { least.wrapping_sub(weight).cast_unsigned() } else { 0 };
    let drop = 127u32.wrapping_sub(fraction).wrapping_add(short);
    let (kept, inexact) = drop_bits(significand.wrapping_shl(lead), drop, rounding, negative);
    if short != 0 && inexact {
        env.status.raise(Status::UNDERFLOW);
    }
    // 正規化数の仮数の最上位のビットが、指数の欄に 1 を足す。
    let field = if weight < least { 0 } else { wide(weight.wrapping_sub(least).cast_unsigned()) };
    let packed = field.wrapping_shl(fraction).wrapping_add(low64(kept));
    let reached = packed.wrapping_shr(fraction);
    if half && env.control.alternative_half {
        if reached > precision.top() {
            env.status.raise(Status::INVALID);
            return sign | 0x7FFF;
        }
    } else if reached >= precision.top() {
        env.status.raise(Status::OVERFLOW);
        env.status.raise(Status::INEXACT);
        return overflowed(precision, negative, rounding);
    }
    if inexact {
        env.status.raise(Status::INEXACT);
    }
    sign | packed
}

/// 大きすぎる値の答え。
///
/// # 契約
/// - 後: 丸め方が 0 から遠ざかる向きなら無限大、でなければ最大の有限の値 @test(overflow_follows_the_direction)
///
/// 篩型で絞らない: 値のビットの並びで、大きさとしては使わない
#[flux_rs::spec(fn(Precision, bool, Rounding) -> u64)]
const fn overflowed(precision: Precision, negative: bool, rounding: Rounding) -> u64 {
    let infinite = match rounding {
        Rounding::Nearest | Rounding::Away => true,
        Rounding::Up => !negative,
        Rounding::Down => negative,
        Rounding::Zero | Rounding::Odd => false,
    };
    let infinity = precision.infinity(negative);
    if infinite { infinity } else { infinity.wrapping_sub(1) }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
