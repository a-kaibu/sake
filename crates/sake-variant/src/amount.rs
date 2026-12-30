//! 数の値と、VARIANT の数の種類の間の変換。
//!
//! 全て Windows 実機 (guest/varnumber.golden・guest/vardec.golden) で測った。
//! - 整数へは一番近い整数 (真ん中なら偶数) へ丸め、範囲の外は DISP_E_OVERFLOW。同じ幅で符号だけが違う整数の間は、ビットをそのまま写す。
//! - 8 バイトの整数へは、浮動小数点の数なら 2 の 62 乗の手前まで。通貨からは、上の語が 0 でなければ切り捨ててから 0 と反対の向きへ一つ進む。
//! - DECIMAL から符号の無い 8 バイトの整数へは、小数点の下の桁が無ければ符号を見ない。

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};

use crate::Refused;
use super::decimal::{Decimal, Precise, nearest, word};
use super::digits::Radix;
use super::number::Number;
mod whole;
pub use whole::Whole;
use whole::{radix_bits, radix_value};
mod rounding;
use rounding::{signed, double, rounded, narrow};

#[cfg(kani)]
mod proofs;

/// 通貨の 1 の値。
pub const UNIT: u128 = 10_000;
/// 符号の無い 32 ビットの上の半分 (最上位のビットの立つ値) の両端。
const HIGH_HALF_32: (u128, u128) = (0x8000_0000, 0xFFFF_FFFF);
/// 符号の無い 64 ビットの上の半分の両端。
const HIGH_HALF_64: (u128, u128) = (0x8000_0000_0000_0000, 0xFFFF_FFFF_FFFF_FFFF);
/// 整数から通貨へ変えられる大きさの最大。
const MONEY_WHOLE: u128 = 922_337_203_685_477;
/// 8 バイトの整数へ変えられる浮動小数点の数の上限 (2 の 62 乗)。
const HUGE_REAL: i128 = 1 << 62;
/// 日時の下限 (この値は入らない)。
const DATE_BELOW: f64 = -657_435.0;
/// 日時の上限 (この値は入らない)。
pub const DATE_ABOVE: f64 = 2_958_466.0;

/// VARIANT の数の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 整数。
    Whole(Whole),
    /// VT_R4。
    Single,
    /// VT_R8。
    Double,
    /// VT_CY。
    Money,
    /// VT_DATE。
    Date,
    /// VT_BOOL。
    Truth,
    /// VT_DECIMAL。
    Decimal,
}

impl Kind {
    /// 種類の番号 `kind` の数の種類。
    ///
    /// # 契約
    /// - 拒む: 数の種類でなければ `None`
    /// - 後: 番号の通り @test(sake::guests varnumber::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(kind: u16) -> Option<Kind> {
        Some(match kind {
            2 => Kind::Whole(Whole::Short),
            3 => Kind::Whole(Whole::Long),
            4 => Kind::Single,
            5 => Kind::Double,
            6 => Kind::Money,
            7 => Kind::Date,
            0xB => Kind::Truth,
            0xE => Kind::Decimal,
            0x10 => Kind::Whole(Whole::Tiny),
            0x11 => Kind::Whole(Whole::Byte),
            0x12 => Kind::Whole(Whole::Word),
            0x13 => Kind::Whole(Whole::Dword),
            0x14 => Kind::Whole(Whole::Huge),
            0x15 => Kind::Whole(Whole::Wide),
            0x16 => Kind::Whole(Whole::Int),
            0x17 => Kind::Whole(Whole::Uint),
            _ => return None,
        })
    }
}

/// VARIANT へ書く数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// 中身の 8 バイト。
    Bits(u64),
    /// DECIMAL。
    Decimal(Decimal),
}

/// 変換の元の数。
#[derive(Debug, Clone, PartialEq)]
pub enum Amount {
    /// 整数。
    Whole(Whole, i128),
    /// VT_BOOL の 16 ビット。
    Truth(i16),
    /// 単精度・倍精度・日時の数。
    Real(f64, Precise),
    /// 通貨。
    Money(i64),
    /// DECIMAL。
    Decimal(Decimal),
    /// 文字列を読んだ数。
    Text(Number),
}

impl Amount {
    /// 種類 `to` の数へ変える。
    ///
    /// # 契約
    /// - 拒む: 範囲の外なら DISP_E_OVERFLOW、桁の多すぎる十六進の文字列と、VT_INT から 8 バイトの整数は DISP_E_TYPEMISMATCH
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varnumber::the_default_host_matches_windows) @test(sake::guests vardec::the_default_host_matches_windows)
    pub fn to(&self, to: Kind) -> Result<Stored, Refused> {
        Ok(Stored::Bits(match to {
            Kind::Whole(to) => self.whole(to)?,
            Kind::Single => u64::from(self.single()?),
            Kind::Double => self.double()?.to_bits(),
            Kind::Money => self.money()?.cast_unsigned(),
            Kind::Date => {
                let serial = self.double()?;
                if serial <= DATE_BELOW || serial >= DATE_ABOVE {
                    return Err(Refused::Overflow);
                }
                serial.to_bits()
            }
            Kind::Truth => if self.truth()? { 0xFFFF } else { 0 },
            Kind::Decimal => return self.decimal().map(Stored::Decimal),
        }))
    }

    /// 整数 `to` のビット。
    ///
    /// # 契約
    /// - 拒む: [`Amount::to`] の拒むもの
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varnumber::the_default_host_matches_windows)
    fn whole(&self, to: Whole) -> Result<u64, Refused> {
        let value = match self {
            Amount::Whole(Whole::Int, _) if to.width() == 64 => return Err(Refused::Mismatch),
            Amount::Whole(from, value) if from.width() == to.width() => return Ok(to.cut(*value)),
            Amount::Whole(_, value) => *value,
            Amount::Truth(value) => return Ok(to.cut(i128::from(*value))),
            Amount::Real(value, _) => {
                let whole = rounded(*value, 1).ok_or(Refused::Overflow)?;
                if to == Whole::Huge && !(-HUGE_REAL..HUGE_REAL).contains(&whole) {
                    return Err(Refused::Overflow);
                }
                whole
            }
            Amount::Money(money) => {
                let (negative, size) = (*money < 0, u128::from(money.unsigned_abs()));
                let away = to == Whole::Huge && *money >> 32 != 0;
                signed(negative, if away { (size / UNIT).saturating_add(1) } else { nearest(size, crate::decimal::By(UNIT)) })
            }
            Amount::Decimal(decimal) => signed(decimal.negative && !(to == Whole::Wide && decimal.scale == 0), decimal.rounded(0)),
            Amount::Text(Number::Radix(radix)) => return to.radix(*radix),
            Amount::Text(Number::Digits(digits)) => {
                let down: &[(u128, u128)] = match to {
                    Whole::Dword | Whole::Uint => &[HIGH_HALF_32],
                    Whole::Wide => &[HIGH_HALF_32, HIGH_HALF_64],
                    Whole::Tiny | Whole::Byte | Whole::Short | Whole::Word | Whole::Long | Whole::Huge | Whole::Int => &[],
                };
                signed(digits.negative(), digits.kept(crate::digits::Keep { places: 0, most: to.most() }, down)?)
            }
        };
        to.fit(value)
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 拒む: 文字列の値が範囲の外なら DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 通貨は 10000 で一度割った値 @test(sake::guests varnumber::the_default_host_matches_windows)
    pub fn double(&self) -> Result<f64, Refused> {
        Ok(match self {
            Amount::Whole(_, value) => double(*value),
            Amount::Truth(value) => f64::from(*value),
            Amount::Real(value, _) => *value,
            Amount::Money(money) => double(i128::from(*money)) / 10_000.0,
            Amount::Decimal(decimal) => decimal.real(),
            Amount::Text(Number::Radix(radix)) => double(radix_value(*radix, 20)?),
            Amount::Text(Number::Digits(digits)) => digits.double()?,
        })
    }

    /// 単精度の数のビット。
    ///
    /// # 契約
    /// - 拒む: 範囲の外と NaN は DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 十進の文字列は直に、他は倍精度から丸める @test(sake::guests vardec::the_default_host_matches_windows)
    fn single(&self) -> Result<u32, Refused> {
        let value = match self {
            Amount::Text(Number::Digits(digits)) => return digits.single().map(f32::to_bits),
            Amount::Text(Number::Radix(radix)) => double(radix_value(*radix, 12)?),
            Amount::Whole(..) | Amount::Truth(_) | Amount::Real(..) | Amount::Money(_) | Amount::Decimal(_) => self.double()?,
        };
        narrow(value).map(|value| low32(ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits))
    }

    /// 通貨 (10000 分の 1 の数)。
    ///
    /// # 契約
    /// - 拒む: 範囲の外なら DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 一番近い値 (真ん中なら偶数)。32 ビットを超える十六進の文字列は符号の無い値 @test(sake::guests vardec::the_default_host_matches_windows)
    pub fn money(&self) -> Result<i64, Refused> {
        let units = |value: i128| value.saturating_mul(10_000);
        let value = match self {
            Amount::Whole(kind, value) => {
                let most = if *kind == Whole::Huge { MONEY_WHOLE.saturating_sub(1) } else { MONEY_WHOLE };
                if value.unsigned_abs() > most {
                    return Err(Refused::Overflow);
                }
                units(*value)
            }
            Amount::Truth(value) => units(i128::from(*value)),
            Amount::Real(value, _) => rounded(*value, 10_000).ok_or(Refused::Overflow)?,
            Amount::Money(money) => return Ok(*money),
            Amount::Decimal(decimal) => signed(decimal.negative, decimal.rounded(4)),
            Amount::Text(Number::Radix(radix)) => {
                let bits = radix_bits(*radix, 21)?;
                if radix.count > 15 {
                    return Err(Refused::Overflow);
                }
                units(match u32::try_from(bits) {
                    Ok(half) => i128::from(half.cast_signed()),
                    Err(_) => i128::from(bits),
                })
            }
            Amount::Text(Number::Digits(digits)) => signed(digits.negative(), digits.rounded(crate::digits::Keep { places: 4, most: 15 })?),
        };
        i64::try_from(value).map_err(|_| Refused::Overflow)
    }

    /// 0 でないか。
    ///
    /// # 契約
    /// - 拒む: 文字列は [`Amount::double`] の拒むもの
    /// - 後: NaN は真、負の 0 は偽 @test(sake::guests varnumber::the_default_host_matches_windows)
    fn truth(&self) -> Result<bool, Refused> {
        self.double().map(|value| value != 0.0)
    }

    /// DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 通貨は小数点の下を 4 桁のままにする @test(sake::guests varnumber::the_default_host_matches_windows)
    pub fn decimal(&self) -> Result<Decimal, Refused> {
        let whole = |value: i128| Decimal { negative: value < 0, scale: 0, value: value.unsigned_abs() };
        Ok(match self {
            Amount::Whole(_, value) => whole(*value),
            Amount::Truth(value) => whole(i128::from(*value)),
            Amount::Real(value, precise) => Decimal::from_real(*value, *precise).ok_or(Refused::Overflow)?,
            Amount::Money(money) => Decimal { negative: *money < 0, scale: 4, value: u128::from(money.unsigned_abs()) },
            Amount::Decimal(decimal) => *decimal,
            Amount::Text(Number::Radix(radix)) => whole(radix_value(*radix, 30)?),
            Amount::Text(Number::Digits(digits)) => digits.decimal()?,
        })
    }
}
