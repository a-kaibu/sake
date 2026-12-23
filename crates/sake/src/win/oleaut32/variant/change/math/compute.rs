//! 二つの値の計算と、符号の反転の、答えの種類と値。
//!
//! 全て Windows 実機 (guest/varadd.golden・varsub.golden・varmul.golden・vardiv.golden・varidiv.golden・varmod.golden・varkinds.golden・varspot.golden) で測った。
//! - 整数の答えが入らなければ VT_UI1・VT_I2・VT_I4・VT_R8 の順に広げ (VT_I8 は VT_R8 へ)、単精度と日時の範囲の外も VT_R8 にする。
//! - VT_R8・VT_CY・VT_DECIMAL の範囲の外と、有限でない答えは DISP_E_OVERFLOW。
//! - 0 での商は、VT_DECIMAL と整数の商なら DISP_E_DIVBYZERO、他は DISP_E_OVERFLOW。
//! - VT_EMPTY との積は、もう一方の値が何でも正の 0。

use super::super::amount::{Amount, Kind, Stored, UNIT, Whole};
use super::super::decimal::{Decimal, Precise, nearest};
use super::super::{DATE, DECIMAL, Refused};
use crate::win::oleaut32::answer::DISP_E_OVERFLOW;
use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};
use super::decimals;
use super::grade::{Grade, Sum};
use super::made::Made;

#[cfg(kani)]
mod proofs;

/// VT_I2。
const SHORT: u16 = 2;
/// VT_I4。
const LONG: u16 = 3;
/// VT_R4。
const SINGLE: u16 = 4;
/// VT_R8。
const DOUBLE: u16 = 5;
/// VT_CY。
const MONEY: u16 = 6;
/// VT_UI1。
const BYTE: u16 = 0x11;
/// VT_I8。
const HUGE: u16 = 0x14;

/// 64 ビットの符号つきの整数に入らない、最小の正の数。
const ABOVE: i128 = 1 << 63;

/// 計算する値。
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Operand {
    /// 種類。
    pub(super) grade: Grade,
    /// 値 (VT_EMPTY は 0)。
    pub(super) amount: Amount,
}

/// 二つの値の和・差・積・商。
///
/// # 契約
/// - 拒む: 規則はこのファイルの先頭
/// - 後: 規則はこのファイルの先頭 @test(sake::guests varadd::the_default_host_matches_windows) @test(sake::guests varsub::the_default_host_matches_windows) @test(sake::guests varmul::the_default_host_matches_windows) @test(sake::guests vardiv::the_default_host_matches_windows) @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Sum, &Operand, &Operand) -> Result<Made, Refused>)]
pub(super) fn computed(sum: Sum, left: &Operand, right: &Operand) -> Result<Made, Refused> {
    let grade = left.grade.with(sum, right.grade);
    let nothing = left.grade == Grade::Empty || right.grade == Grade::Empty;
    match grade {
        Grade::Decimal if sum == Sum::Multiply && nothing => Ok(Made::decimal(decimals::ZERO)),
        Grade::Decimal => decimal(sum, &left.amount, &right.amount).map(Made::decimal),
        Grade::Empty | Grade::Byte | Grade::Short | Grade::Long | Grade::Huge => {
            // 真偽の値か VT_EMPTY と VT_EMPTY の積だけは、他の整数の積と同じに値の幅だけを書く。
            let narrow = matches!((&left.amount, &right.amount), (Amount::Truth(_), _) | (_, Amount::Truth(_))) || left.grade == right.grade;
            if sum == Sum::Multiply && nothing && !narrow {
                return Ok(Made::zero(number(grade)));
            }
            let value = exact(sum, &left.amount, &right.amount);
            // VT_I8 の、ちょうど 2 の 63 乗の積は、64 ビットで回って最小になる。
            let wraps = sum == Sum::Multiply && grade == Grade::Huge && value == ABOVE;
            let made = whole(grade, if wraps { value.saturating_neg() } else { value }).map_or_else(|| real(sum, Grade::Double, &left.amount, &right.amount), Ok)?;
            Ok(if sum == Sum::Multiply && grade == Grade::Long { made.wide() } else { made })
        }
        Grade::Single | Grade::Double | Grade::Date | Grade::Money if sum == Sum::Multiply && nothing => Ok(Made::zero(number(grade))),
        Grade::Single | Grade::Double | Grade::Date => real(sum, grade, &left.amount, &right.amount),
        Grade::Money => money(sum, &left.amount, &right.amount),
    }
}

/// 計算の種類 `grade` の答えの、種類の番号。
///
/// # 契約
/// - 後: VT_EMPTY の計算は VT_I2 @test(sake::guests varadd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Grade) -> u16)]
const fn number(grade: Grade) -> u16 {
    match grade {
        Grade::Byte => BYTE,
        Grade::Empty | Grade::Short => SHORT,
        Grade::Long => LONG,
        Grade::Huge => HUGE,
        Grade::Single => SINGLE,
        Grade::Double => DOUBLE,
        Grade::Money => MONEY,
        Grade::Date => DATE,
        Grade::Decimal => DECIMAL,
    }
}

/// 整数 `amount` の値。
///
/// # 契約
/// - 後: 整数と真偽の値の正確な値。他の数は 0
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&Amount) -> i128)]
fn integer(amount: &Amount) -> i128 {
    match amount {
        Amount::Whole(_, value) => *value,
        Amount::Truth(value) => i128::from(*value),
        Amount::Real(..) | Amount::Money(_) | Amount::Decimal(_) | Amount::Text(_) => 0,
    }
}

/// 整数の和・差・積。
///
/// # 契約
/// - 後: 64 ビットの整数どうしなら正確な値 @test(sake::guests varmul::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Sum, &Amount, &Amount) -> i128)]
fn exact(sum: Sum, left: &Amount, right: &Amount) -> i128 {
    let (first, second) = (integer(left), integer(right));
    match sum {
        Sum::Subtract => first.saturating_sub(second),
        Sum::Multiply => first.saturating_mul(second),
        Sum::Add | Sum::Divide | Sum::Whole | Sum::Rest => first.saturating_add(second),
    }
}

/// 整数の答え `value` を、種類 `grade` から広げて最初に入る種類で書く。
///
/// # 契約
/// - 拒む: VT_I4 か、VT_I8 の計算で VT_I8 に入らなければ `None`
/// - 後: VT_I4 から VT_I8 へは広げない @kani(oleaut_whole_widens) @test(sake::guests varadd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (範囲を確かめる)
#[flux_rs::spec(fn(Grade, i128) -> Option<Made>)]
fn whole(grade: Grade, value: i128) -> Option<Made> {
    if grade == Grade::Huge {
        return i64::try_from(value).ok().map(|value| Made::value(HUGE, &value.to_le_bytes()));
    }
    if grade == Grade::Byte && let Ok(value) = u8::try_from(value) {
        return Some(Made::value(BYTE, &[value]));
    }
    if grade != Grade::Long && let Ok(value) = i16::try_from(value) {
        return Some(Made::value(SHORT, &value.to_le_bytes()));
    }
    i32::try_from(value).ok().map(|value| Made::value(LONG, &value.to_le_bytes()))
}

/// 倍精度の計算の答えを、種類 `grade` で書く。
///
/// # 契約
/// - 拒む: 0 での商と、有限でない答えは DISP_E_OVERFLOW。ただし単精度の和と差と積は断らない
/// - 後: 単精度か日時に入らなければ VT_R8 @test(sake::guests varadd::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Sum, Grade, &Amount, &Amount) -> Result<Made, Refused>)]
fn real(sum: Sum, grade: Grade, left: &Amount, right: &Amount) -> Result<Made, Refused> {
    let (first, second) = (left.double()?, right.double()?);
    let (a, b) = (first.to_bits(), second.to_bits());
    let made = f64::from_bits(match sum {
        Sum::Subtract => ieee::add(Size::Double, a, b, true, Mode::NEAREST),
        Sum::Multiply => ieee::mul(Size::Double, a, b, Mode::NEAREST),
        Sum::Divide => ieee::div(Size::Double, a, b, Mode::NEAREST),
        Sum::Add | Sum::Whole | Sum::Rest => ieee::add(Size::Double, a, b, false, Mode::NEAREST),
    }.bits);
    if !made.is_finite() && (sum == Sum::Divide || grade != Grade::Single) {
        return Err(Refused::Overflow);
    }
    Ok(written(grade, made))
}

/// 倍精度の数 `value` を、種類 `grade` で書く。
///
/// # 契約
/// - 後: 単精度か日時に入らなければ VT_R8 @test(sake::guests varadd::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Grade, f64) -> Made)]
fn written(grade: Grade, value: f64) -> Made {
    let amount = Amount::Real(value, Precise::Fifteen);
    if grade == Grade::Single && let Ok(Stored::Bits(bits)) = amount.to(Kind::Single) {
        return Made::value(SINGLE, &low32(bits).to_le_bytes());
    }
    let kind = if grade == Grade::Date && amount.to(Kind::Date).is_ok() { DATE } else { DOUBLE };
    Made::value(kind, &value.to_bits().to_le_bytes())
}

/// 通貨の和・差・積。
///
/// # 契約
/// - 拒む: [`Amount::to`] の拒むもの、和と差の範囲の外は DISP_E_OVERFLOW
/// - 後: 通貨どうしの積は一番近い値 (真ん中なら偶数)、整数との積は正確。積の範囲の外は、途中の値を答えの置き場所に残す DISP_E_OVERFLOW: 通貨どうしなら 64 ビットの最小、VT_I8 となら下の 64 ビット @test(sake::guests varmul::the_default_host_matches_windows) @test(sake::guests varspot::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Sum, &Amount, &Amount) -> Result<Made, Refused>)]
fn money(sum: Sum, left: &Amount, right: &Amount) -> Result<Made, Refused> {
    let made = |value: i64| Made::value(MONEY, &value.to_le_bytes());
    if sum != Sum::Multiply {
        let units = |amount: &Amount| match amount.to(Kind::Money)? {
            Stored::Bits(bits) => Ok(i128::from(bits.cast_signed())),
            Stored::Decimal(_) => Err(Refused::Overflow),
        };
        let (first, second) = (units(left)?, units(right)?);
        let value = if sum == Sum::Subtract { first.saturating_sub(second) } else { first.saturating_add(second) };
        return i64::try_from(value).map(made).map_err(|_| Refused::Overflow);
    }
    let (money, by) = match (left, right) {
        (Amount::Money(money), by) | (by, Amount::Money(money)) => (*money, by),
        _ => return Err(Refused::Overflow),
    };
    let huge = matches!(by, Amount::Whole(Whole::Huge, _));
    // (値, VT_I8 との積か通貨どうしの積の、範囲の外で残す値)
    let (value, over) = if let Amount::Money(other) = by {
        let product = i128::from(money).saturating_mul(i128::from(*other));
        let size = nearest(product.unsigned_abs(), UNIT).cast_signed();
        (if product < 0 { size.saturating_neg() } else { size }, Some(i64::MIN))
    } else {
        let times = integer(by);
        let low = i64::try_from(times).ok().filter(|_| huge).map(|times| money.wrapping_mul(times));
        (i128::from(money).saturating_mul(times), low)
    };
    match (i64::try_from(value), over) {
        // VT_I8 との積は、大きさが 2 の 63 乗なら負でも範囲の外。
        (Ok(value), _) if !huge || value != i64::MIN => Ok(made(value)),
        (_, Some(rest)) => Ok(Made::failure(DISP_E_OVERFLOW, &rest.to_le_bytes())),
        (_, None) => Err(Refused::Overflow),
    }
}

/// DECIMAL の和・差・積・商。
///
/// # 契約
/// - 拒む: 範囲の外なら DISP_E_OVERFLOW、0 での商は DISP_E_DIVBYZERO
/// - 後: [`decimals`] の答え @test(sake::guests vardecs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(Sum, &Amount, &Amount) -> Result<Decimal, Refused>)]
fn decimal(sum: Sum, left: &Amount, right: &Amount) -> Result<Decimal, Refused> {
    let (first, second) = (left.decimal()?, right.decimal()?);
    match sum {
        Sum::Subtract => decimals::difference(first, second),
        Sum::Multiply => decimals::product(first, second),
        Sum::Divide if second.value == 0 => Err(Refused::DivideByZero),
        Sum::Divide => decimals::quotient(first, second),
        Sum::Add | Sum::Whole | Sum::Rest => decimals::sum(first, second),
    }
}

/// 計算の種類 `grade` の、整数 `left` と `right` の商か余り `sum`。
///
/// # 契約
/// - 拒む: 0 で割れば DISP_E_DIVBYZERO、VT_I4 か VT_I8 の答えが入らなければ DISP_E_OVERFLOW
/// - 後: 商は 0 の向きへ切り捨て、余りは `left` の符号。VT_I2 に入らなければ VT_I4 @kani(oleaut_whole_quotients) @test(sake::guests varidiv::the_default_host_matches_windows) @test(sake::guests varmod::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (0 と範囲を確かめる)
#[flux_rs::spec(fn(Sum, Grade, i64, i64) -> Result<Made, Refused>)]
pub(super) fn divided(sum: Sum, grade: Grade, left: i64, right: i64) -> Result<Made, Refused> {
    let (left, right) = (i128::from(left), i128::from(right));
    let value = if sum == Sum::Rest { left.checked_rem(right) } else { left.checked_div(right) };
    whole(grade, value.ok_or(Refused::DivideByZero)?).ok_or(Refused::Overflow)
}

/// 符号を返した値。`bits` は、浮動小数点の数の中身。
///
/// # 契約
/// - 拒む: 通貨の最小は DISP_E_OVERFLOW
/// - 後: VT_UI1 の 0 は VT_UI1、他の整数は VT_I2 から、VT_I8 は VT_I8 のまま、入らなければ広げる。浮動小数点の数は NaN でも符号のビットだけを返し、範囲の外になった日時は VT_R8、DECIMAL は 0 でも符号を返す @test(sake::guests varkinds::the_default_host_matches_windows)
///
/// 篩型で絞らない: ビットはどの値でも (最上位のビットを返すだけ)
#[flux_rs::spec(fn(&Operand, u64) -> Result<Made, Refused>)]
pub(super) fn negated(value: &Operand, bits: u64) -> Result<Made, Refused> {
    let opposite = f64::from_bits(bits ^ (1 << 63));
    Ok(match value.grade {
        // VT_EMPTY の答えだけは、値を 32 ビットで書く。
        Grade::Empty => Made::value(SHORT, &[0; 4]),
        Grade::Byte | Grade::Short | Grade::Long | Grade::Huge => {
            let size = integer(&value.amount).saturating_neg();
            return whole(value.grade, size).map_or_else(|| Ok(written(Grade::Double, -value.amount.double()?)), Ok);
        }
        Grade::Single => Made::value(SINGLE, &(low32(bits) ^ (1 << 31)).to_le_bytes()),
        Grade::Double | Grade::Date => written(value.grade, opposite),
        Grade::Money => return money(Sum::Subtract, &Amount::Money(0), &value.amount),
        Grade::Decimal => {
            let decimal = value.amount.decimal()?;
            Made::decimal(Decimal { negative: !decimal.negative, ..decimal })
        }
    })
}
