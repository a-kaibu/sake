//! 読んだ数の文字列の値と、種類ごとの桁の扱い。
//!
//! 全て Windows 実機 (guest/vardec.golden) で測った。
//! - 整数と通貨は、全ての桁を見て一番近い整数 (真ん中なら偶数) へ丸める。
//! - 倍精度は始めの 19 桁、単精度は 12 桁だけを使い、その値に一番近い数にする。
//! - DECIMAL は始めの 30 桁を残し、96 ビットに入る一番多い桁へ丸める。

use super::Refused;
use super::decimal::{Decimal, PLACES};

#[cfg(kani)]
mod proofs;

/// 倍精度の数に使う桁の数。
const DOUBLE_DIGITS: usize = 19;
/// 単精度の数に使う桁の数。
const SINGLE_DIGITS: usize = 12;
/// DECIMAL に残す桁の数。
const DECIMAL_DIGITS: usize = 30;
/// DECIMAL の整数の部分の桁の数の最大。
const DECIMAL_WHOLE: i32 = 29;
/// 0 でない DECIMAL として桁を残す、一番上の桁の位置の最小。
const DECIMAL_LEAST: i32 = -28;

/// 十進の数。値は `digits` を並べた整数に 10 の `exponent` 乗を掛けたもの。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Digits {
    /// 負か (0 にも付く)。
    negative: bool,
    /// 先頭と終わりの 0 を除いた数字 (0 なら 0 一つ)。
    digits: Vec<u8>,
    /// 10 の冪。
    exponent: i32,
}

/// 十六進か八進の数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Radix {
    /// 値。64 ビットに入らなければ `None`。
    pub(super) bits: Option<u64>,
    /// 先頭の 0 を除いた数字の数。
    pub(super) count: usize,
}

/// 桁の数。
///
/// # 契約
/// - 後: i32 に入らなければ i32 の最大
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&[u8]) -> i32)]
pub(super) fn length(digits: &[u8]) -> i32 {
    let mut count = 0i32;
    for _ in digits {
        count = count.saturating_add(1);
    }
    count
}

/// 整数へ切り捨てた残り。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rest {
    /// 半分より小さい。
    Below,
    /// ちょうど半分。
    Half,
    /// 半分より大きい。
    Above,
}

impl Digits {
    /// 数字 `digits` を並べた整数に 10 の `exponent` 乗を掛けた数。
    ///
    /// # 契約
    /// - 後: 先頭の 0 を除き、終わりの 0 は冪へ移す。0 は冪を保つ @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 冪は飽和の足し算をするだけ
    #[flux_rs::spec(fn(bool, &[u8], i32) -> Digits)]
    pub(super) fn new(negative: bool, digits: &[u8], exponent: i32) -> Digits {
        let mut digits: Vec<u8> = digits.iter().copied().skip_while(|&digit| digit == 0).collect();
        if digits.is_empty() {
            return Digits { negative, digits: vec![0], exponent };
        }
        let mut exponent = exponent;
        while digits.last() == Some(&0) {
            digits.pop();
            exponent = exponent.saturating_add(1);
        }
        Digits { negative, digits, exponent }
    }

    /// 負か。
    ///
    /// # 契約
    /// - 後: [`Digits::new`] に渡した印
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(super) const fn negative(&self) -> bool {
        self.negative
    }

    /// 整数の部分の桁の数 (負なら、小数点と始めの数字の間の 0 の数)。
    ///
    /// # 契約
    /// - 後: 桁の数と冪の和
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> i32)]
    pub(super) fn point(&self) -> i32 {
        length(&self.digits).saturating_add(self.exponent)
    }

    /// 10 の `places` 乗を掛けた大きさを、整数へ切り捨てた値と、捨てた残り。
    ///
    /// # 契約
    /// - 拒む: 整数が 38 桁を超えれば `None`
    /// - 後: 符号は見ない @kani(oleaut_digits_split)
    ///
    /// 篩型で絞らない: 桁の位置は飽和の足し算をして比べるだけ
    #[flux_rs::spec(fn(&Self, i32) -> Option<(u128, Rest)>)]
    fn split(&self, places: i32) -> Option<(u128, Rest)> {
        let point = self.point().saturating_add(places);
        let Ok(count) = usize::try_from(point) else { return Some((0, Rest::Below)) };
        if count > 38 {
            return None;
        }
        let mut whole = 0u128;
        for index in 0..count {
            whole = whole.saturating_mul(10).saturating_add(u128::from(self.digits.get(index).copied().unwrap_or(0)));
        }
        let rest = match self.digits.get(count).copied().unwrap_or(0) {
            0..5 => Rest::Below,
            5 if self.digits.len() == count.saturating_add(1) => Rest::Half,
            _ => Rest::Above,
        };
        Some((whole, rest))
    }

    /// 10 の `places` 乗を掛けた大きさを、一番近い整数 (真ん中なら偶数) へ丸める。整数の部分が `most` 桁を超えれば断る。
    ///
    /// # 契約
    /// - 拒む: `most` 桁を超えれば (0 でも、冪を足した桁が超えれば) DISP_E_OVERFLOW
    /// - 後: 符号は見ない @kani(oleaut_digits_split) @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 桁の数は比べるだけ
    #[flux_rs::spec(fn(&Self, i32, i32) -> Result<u128, Refused>)]
    pub(super) fn rounded(&self, places: i32, most: i32) -> Result<u128, Refused> {
        self.kept(places, most, &[])
    }

    /// [`Digits::rounded`] と同じ。ただし、切り捨てた値が `down` のどれかの範囲に在れば切り捨てる。
    ///
    /// # 契約
    /// - 拒む: [`Digits::rounded`] の拒むもの
    /// - 後: Windows の符号の無い整数は、上の半分の範囲で繰り上げない @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 桁の数は比べるだけ
    #[flux_rs::spec(fn(&Self, i32, i32, &[(u128, u128)]) -> Result<u128, Refused>)]
    pub(super) fn kept(&self, places: i32, most: i32, down: &[(u128, u128)]) -> Result<u128, Refused> {
        if self.point() > most {
            return Err(Refused::Overflow);
        }
        let (whole, rest) = self.split(places).ok_or(Refused::Overflow)?;
        let up = match rest {
            Rest::Below => false,
            Rest::Half => !whole.is_multiple_of(2),
            Rest::Above => true,
        };
        let kept = down.iter().any(|&(first, last)| first <= whole && whole <= last);
        Ok(if up && !kept { whole.saturating_add(1) } else { whole })
    }

    /// 始めの `count` 桁の値の綴り (`整数e冪`)。
    ///
    /// # 契約
    /// - 後: 符号と、桁を並べた整数と、冪
    ///
    /// 篩型で絞らない: 桁の数は飽和の引き算をするだけ
    #[flux_rs::spec(fn(&Self, usize) -> String)]
    fn spelled(&self, count: usize) -> String {
        let mut text = String::from(if self.negative { "-" } else { "" });
        text.extend(self.digits.iter().take(count).map(|&digit| char::from(digit.saturating_add(b'0'))));
        format!("{text}e{}", self.exponent.saturating_add(length(self.digits.get(count..).unwrap_or_default())))
    }

    /// 倍精度の数。
    ///
    /// # 契約
    /// - 拒む: 無限になれば DISP_E_OVERFLOW
    /// - 後: 始めの 19 桁の値に一番近い数 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<f64, Refused>)]
    pub(super) fn double(&self) -> Result<f64, Refused> {
        self.spelled(DOUBLE_DIGITS).parse::<f64>().ok().filter(|value| value.is_finite()).ok_or(Refused::Overflow)
    }

    /// 単精度の数。
    ///
    /// # 契約
    /// - 拒む: 無限になれば DISP_E_OVERFLOW
    /// - 後: 始めの 12 桁の値に一番近い数 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<f32, Refused>)]
    pub(super) fn single(&self) -> Result<f32, Refused> {
        self.spelled(SINGLE_DIGITS).parse::<f32>().ok().filter(|value| value.is_finite()).ok_or(Refused::Overflow)
    }

    /// DECIMAL。
    ///
    /// # 契約
    /// - 拒む: 整数の部分が 29 桁を超えるか、96 ビットに入らなければ DISP_E_OVERFLOW
    /// - 後: 桁の数は 28 と書かれた桁の数の小さい方から、96 ビットに入るまで減らす。小さすぎる数は桁の数も 0 @test(sake::guests vardec::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Self) -> Result<Decimal, Refused>)]
    pub(super) fn decimal(&self) -> Result<Decimal, Refused> {
        let dropped = length(self.digits.get(DECIMAL_DIGITS..).unwrap_or_default());
        let kept: Vec<u8> = self.digits.iter().copied().take(DECIMAL_DIGITS).collect();
        let short = Digits::new(self.negative, &kept, self.exponent.saturating_add(dropped));
        if self.point() < DECIMAL_LEAST {
            return Ok(Decimal { negative: self.negative, scale: 0, value: 0 });
        }
        let most = short.exponent.min(0).unsigned_abs().min(PLACES);
        for scale in (0..=most).rev() {
            let value = self.kept(scale.cast_signed(), DECIMAL_WHOLE, &[])?;
            if let Some(decimal) = Decimal::of(self.negative, scale, value) {
                return Ok(decimal);
            }
        }
        Err(Refused::Overflow)
    }
}
