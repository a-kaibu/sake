//! 数の値と、VARIANT の数の種類の間の変換。
//!
//! 全て Windows 実機 (guest/varnumber.golden・guest/vardec.golden) で測った。
//! - 整数へは一番近い整数 (真ん中なら偶数) へ丸め、範囲の外は DISP_E_OVERFLOW。同じ幅で符号だけが違う整数の間は、ビットをそのまま写す。
//! - 8 バイトの整数へは、浮動小数点の数なら 2 の 62 乗の手前まで。通貨からは、上の語が 0 でなければ切り捨ててから 0 と反対の向きへ一つ進む。
//! - DECIMAL から符号の無い 8 バイトの整数へは、小数点の下の桁が無ければ符号を見ない。

use sake_cpu::alu::low32;
use sake_cpu::ieee::{self, Mode, Size};

use super::Refused;
use super::decimal::{Decimal, Precise, nearest, word};
use super::digits::Radix;
use super::number::Number;

#[cfg(kani)]
mod proofs;

/// 通貨の 1 の値。
pub(super) const UNIT: u128 = 10_000;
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
pub(super) const DATE_ABOVE: f64 = 2_958_466.0;

/// VARIANT の整数の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whole {
    /// VT_I1。
    Tiny,
    /// VT_UI1。
    Byte,
    /// VT_I2。
    Short,
    /// VT_UI2。
    Word,
    /// VT_I4。
    Long,
    /// VT_UI4。
    Dword,
    /// VT_I8。
    Huge,
    /// VT_UI8。
    Wide,
    /// VT_INT。
    Int,
    /// VT_UINT。
    Uint,
}

impl Whole {
    /// ビットの数。
    ///
    /// # 契約
    /// - 後: 8・16・32・64 のどれか @flux
    #[flux_rs::spec(fn(Self) -> u32{v: v == 8 || v == 16 || v == 32 || v == 64})]
    const fn width(self) -> u32 {
        match self {
            Whole::Tiny | Whole::Byte => 8,
            Whole::Short | Whole::Word => 16,
            Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => 32,
            Whole::Huge | Whole::Wide => 64,
        }
    }

    /// 符号つきか。
    ///
    /// # 契約
    /// - 後: 名前の通り
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> bool)]
    const fn signed(self) -> bool {
        matches!(self, Whole::Tiny | Whole::Short | Whole::Long | Whole::Huge | Whole::Int)
    }

    /// 下の幅のビット `bits` の値。
    ///
    /// # 契約
    /// - 後: 幅の外のビットは見ない @kani(oleaut_variant_number)
    ///
    /// 篩型で絞らない: ビットはどの値でも (幅で切るだけ)
    #[flux_rs::spec(fn(Self, u64) -> i128)]
    pub(super) fn value(self, bits: u64) -> i128 {
        let above = 64u32.saturating_sub(self.width());
        let top = bits << above;
        if self.signed() { i128::from(top.cast_signed() >> above) } else { i128::from(top >> above) }
    }

    /// 値 `value` を幅で切ったビット。
    ///
    /// # 契約
    /// - 後: 幅の中のビットだけで、[`Whole::value`] の逆 @kani(oleaut_variant_number)
    ///
    /// 篩型で絞らない: 値はどの値でも (幅で切るだけ)
    #[flux_rs::spec(fn(Self, i128) -> u64)]
    fn cut(self, value: i128) -> u64 {
        let mask = u64::MAX >> 64u32.saturating_sub(self.width());
        let value = value.cast_unsigned();
        (u64::from(word(value, 32)) << 32 | u64::from(word(value, 0))) & mask
    }

    /// 範囲の中の値 `value` のビット。
    ///
    /// # 契約
    /// - 拒む: 種類の範囲の外なら DISP_E_OVERFLOW
    /// - 後: [`Whole::value`] で元の値に戻る @kani(oleaut_variant_number)
    ///
    /// 篩型で絞らない: 値はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(Self, i128) -> Result<u64, Refused>)]
    fn fit(self, value: i128) -> Result<u64, Refused> {
        let bits = self.cut(value);
        if self.value(bits) == value { Ok(bits) } else { Err(Refused::Overflow) }
    }

    /// 十進の文字列の、整数の部分の桁の数の最大。0 に大きな指数を付けた文字列だけが、値でなくこの数で断られる。
    ///
    /// # 契約
    /// - 後: 4 バイトの整数を通る種類は 10、VT_I8 は 19、他は 20 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> i32)]
    const fn most(self) -> i32 {
        match self {
            Whole::Long | Whole::Word | Whole::Int => 10,
            Whole::Huge => 19,
            Whole::Tiny | Whole::Byte | Whole::Short | Whole::Dword | Whole::Uint | Whole::Wide => 20,
        }
    }

    /// 十六進と八進の文字列の、桁の数の最大。
    ///
    /// # 契約
    /// - 後: 2 バイトの整数を通る種類は 12、4 バイトを通る種類は 11、8 バイトは 21 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self) -> usize)]
    const fn most_radix(self) -> usize {
        match self {
            Whole::Tiny | Whole::Byte | Whole::Short => 12,
            Whole::Word | Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => 11,
            Whole::Huge | Whole::Wide => 21,
        }
    }

    /// 十六進か八進の数 `radix` のビット。
    ///
    /// # 契約
    /// - 拒む: 桁が多すぎれば DISP_E_TYPEMISMATCH、幅に入らなければ DISP_E_OVERFLOW
    /// - 後: 1・2 バイトの種類は、32 ビットを超える値なら下の 16 ビットだけを見る @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(Self, Radix) -> Result<u64, Refused>)]
    fn radix(self, radix: Radix) -> Result<u64, Refused> {
        let bits = radix_bits(radix, self.most_radix())?;
        let half = u32::try_from(bits).ok();
        let long = || half.map(u32::cast_signed).map(i128::from).ok_or(Refused::Overflow);
        match self {
            Whole::Huge | Whole::Wide => Ok(bits),
            Whole::Long | Whole::Dword | Whole::Int | Whole::Uint => long().map(|value| self.cut(value)),
            Whole::Word => self.fit(long()?),
            Whole::Tiny | Whole::Byte | Whole::Short => {
                let short = if bits <= 0xFFFF || half.is_none() { Whole::Short.value(bits) } else { long()? };
                Whole::Short.fit(short)?;
                self.fit(short)
            }
        }
    }
}

/// 桁の数が `most` 以下の十六進か八進の数のビット。
///
/// # 契約
/// - 拒む: 桁が多ければ DISP_E_TYPEMISMATCH、64 ビットに入らなければ DISP_E_OVERFLOW
/// - 後: 値 @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は比べるだけ
#[flux_rs::spec(fn(Radix, usize) -> Result<u64, Refused>)]
fn radix_bits(radix: Radix, most: usize) -> Result<u64, Refused> {
    if radix.count > most { Err(Refused::Mismatch) } else { radix.bits.ok_or(Refused::Overflow) }
}

/// 桁の数が `most` 以下の十六進か八進の数の、符号つきの値。
///
/// # 契約
/// - 拒む: [`radix_bits`] の拒むもの
/// - 後: 32 ビットに入れば 32 ビットの、他は 64 ビットの符号つきの整数 @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は比べるだけ
#[flux_rs::spec(fn(Radix, usize) -> Result<i128, Refused>)]
fn radix_value(radix: Radix, most: usize) -> Result<i128, Refused> {
    let bits = radix_bits(radix, most)?;
    Ok(u32::try_from(bits).map_or_else(|_| i128::from(bits.cast_signed()), |half| i128::from(half.cast_signed())))
}

/// VARIANT の数の種類。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (決まった表を引くだけ)
    #[flux_rs::spec(fn(u16) -> Option<Kind>)]
    pub(super) const fn of(kind: u16) -> Option<Kind> {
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
pub(super) enum Stored {
    /// 中身の 8 バイト。
    Bits(u64),
    /// DECIMAL。
    Decimal(Decimal),
}

/// 変換の元の数。
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Amount {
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

/// 大きさ `size` と符号から作る整数。
///
/// # 契約
/// - 後: i128 に入らない大きさは飽和する
///
/// 篩型で絞らない: 大きさはどの値でも (飽和するだけ)
#[flux_rs::spec(fn(bool, u128) -> i128)]
const fn signed(negative: bool, size: u128) -> i128 {
    if negative { 0i128.saturating_sub_unsigned(size) } else { 0i128.saturating_add_unsigned(size) }
}

/// 64 ビットに入る整数 `value` に一番近い倍精度の数。
///
/// # 契約
/// - 後: 上と下の 32 ビットは正確で、丸めるのは足すときの一度だけ @test(sake::guests varnumber::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (下の 64 ビットの大きさを使う)
#[flux_rs::spec(fn(i128) -> f64)]
fn double(value: i128) -> f64 {
    let size = value.unsigned_abs();
    let size = f64::from(word(size, 32)) * 4_294_967_296.0 + f64::from(word(size, 0));
    if value < 0 { -size } else { size }
}

/// 倍精度の数 `value` の `by` 倍に、一番近い整数 (真ん中なら偶数)。
///
/// # 契約
/// - 拒む: NaN と無限と、大きさが 2 の 113 乗以上の数は `None`
/// - 後: 掛け算で丸めない @kani(oleaut_real_rounds)
///
/// 篩型で絞らない: 倍数は 14 ビットまでで使い、積は u128 に入る (飽和の掛け算)
#[flux_rs::spec(fn(f64, u32) -> Option<i128>)]
fn rounded(value: f64, by: u32) -> Option<i128> {
    let bits = value.to_bits();
    let field = low32(bits >> 52) & 0x7FF;
    let fraction = bits & 0xF_FFFF_FFFF_FFFF;
    let mantissa = if field == 0 { fraction } else { fraction | (1 << 52) };
    let product = u128::from(mantissa).saturating_mul(u128::from(by));
    // 値は product * 2^(field - 1075)。
    let size = match field {
        1136.. => return None,
        1075..=1135 => product << field.saturating_sub(1075),
        975..=1074 => nearest(product, 1u128 << 1075u32.saturating_sub(field)),
        0..=974 => 0,
    };
    Some(signed(value.is_sign_negative(), size))
}

/// 倍精度の数 `value` を単精度へ丸める。
///
/// # 契約
/// - 拒む: 答えが無限か NaN なら DISP_E_OVERFLOW
/// - 後: 一番近い単精度の数 (真ん中なら偶数) @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(f64) -> Result<f64, Refused>)]
fn narrow(value: f64) -> Result<f64, Refused> {
    let bits = ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits;
    let single = f64::from(f32::from_bits(sake_cpu::alu::low32(bits)));
    if single.is_finite() { Ok(single) } else { Err(Refused::Overflow) }
}

impl Amount {
    /// 種類 `to` の数へ変える。
    ///
    /// # 契約
    /// - 拒む: 範囲の外なら DISP_E_OVERFLOW、桁の多すぎる十六進の文字列と、VT_INT から 8 バイトの整数は DISP_E_TYPEMISMATCH
    /// - 後: 規則はこのファイルの先頭 @test(sake::guests varnumber::the_default_host_matches_windows) @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self, Kind) -> Result<Stored, Refused>)]
    pub(super) fn to(&self, to: Kind) -> Result<Stored, Refused> {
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self, Whole) -> Result<u64, Refused>)]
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
                signed(negative, if away { size.checked_div(UNIT).unwrap_or(0).saturating_add(1) } else { nearest(size, UNIT) })
            }
            Amount::Decimal(decimal) => signed(decimal.negative && !(to == Whole::Wide && decimal.scale == 0), decimal.rounded(0)),
            Amount::Text(Number::Radix(radix)) => return to.radix(*radix),
            Amount::Text(Number::Digits(digits)) => {
                let down: &[(u128, u128)] = match to {
                    Whole::Dword | Whole::Uint => &[HIGH_HALF_32],
                    Whole::Wide => &[HIGH_HALF_32, HIGH_HALF_64],
                    Whole::Tiny | Whole::Byte | Whole::Short | Whole::Word | Whole::Long | Whole::Huge | Whole::Int => &[],
                };
                signed(digits.negative(), digits.kept(0, to.most(), down)?)
            }
        };
        to.fit(value)
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 拒む: 文字列の値が範囲の外なら DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 通貨は 10000 で一度割った値 @test(sake::guests varnumber::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<f64, Refused>)]
    pub(super) fn double(&self) -> Result<f64, Refused> {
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<u32, Refused>)]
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
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<i64, Refused>)]
    fn money(&self) -> Result<i64, Refused> {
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
                units(u32::try_from(bits).map_or(i128::from(bits), |half| i128::from(half.cast_signed())))
            }
            Amount::Text(Number::Digits(digits)) => signed(digits.negative(), digits.rounded(4, 15)?),
        };
        i64::try_from(value).map_err(|_| Refused::Overflow)
    }

    /// 0 でないか。
    ///
    /// # 契約
    /// - 拒む: 文字列は [`Amount::double`] の拒むもの
    /// - 後: NaN は真、負の 0 は偽 @test(sake::guests varnumber::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<bool, Refused>)]
    fn truth(&self) -> Result<bool, Refused> {
        self.double().map(|value| value != 0.0)
    }

    /// DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 96 ビットに入らなければ DISP_E_OVERFLOW、桁の多すぎる十六進の文字列は DISP_E_TYPEMISMATCH
    /// - 後: 通貨は小数点の下を 4 桁のままにする @test(sake::guests varnumber::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<Decimal, Refused>)]
    pub(super) fn decimal(&self) -> Result<Decimal, Refused> {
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
