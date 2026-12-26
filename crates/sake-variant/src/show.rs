//! 数を文字列にする書き方。
//!
//! 全て Windows 実機 (guest/varnumber.golden・guest/vardec.golden) で測った。有効な桁は倍精度なら 15、単精度なら 7 で、終わりの 0 は除く。値がその桁の数以上か、
//! 小数点の後の桁がその数を超えるなら、二桁以上の指数を付ける。通貨と DECIMAL は指数を付けない。

use core::num::ParseIntError;

use sake_mem::guest::host_len;

use sake_num::{Absent, OrAbsent as _};
use super::decimal::{Decimal, Precise};
use super::digits::length;

/// 倍精度か単精度の数 `value` の文字列。
///
/// # 契約
/// - 後: 規則はこのファイルの先頭。負の 0 は `0` で、無限と NaN は C ランタイムの綴り @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub fn real(value: f64, precise: Precise) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_nan() {
        return format!("{sign}1.#{}", if value.is_sign_negative() { "IND" } else { "QNAN" });
    }
    if value.is_infinite() {
        return format!("{sign}1.#INF");
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let (after, most) = match precise {
        Precise::Seven => (6, 7i32),
        Precise::Fifteen => (14, 15),
    };
    let spelled = format!("{:.after$e}", value.abs());
    let (mantissa, exponent) = spelled.split_once('e').absent(Absent::NotFound, (&spelled, "0"));
    let exponent: i32 = match exponent.parse() {
        Ok(exponent) => exponent,
        Err(ParseIntError { .. }) => 0,
    };
    let digits = mantissa.replace('.', "");
    let digits = digits.trim_end_matches('0');
    let count = length(digits.as_bytes());
    let places = count.saturating_sub(1).saturating_sub(exponent);
    if exponent < most && places <= most {
        return format!("{sign}{}", pointed(digits, places));
    }
    let mark = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}E{mark}{:02}", pointed(digits, count.saturating_sub(1)), exponent.unsigned_abs())
}

/// 整数の綴り `digits` の、下から `places` 桁の前に小数点を置く。
///
/// # 契約
/// - 後: 足りない桁は 0 で補い、小数点の後の終わりの 0 は置いたまま。`places` が負なら 0 を後ろに足す @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 桁の数は飽和の計算をするだけ
fn pointed(digits: &str, places: i32) -> String {
    let after = host_len(places.max(0).unsigned_abs());
    let zeros = host_len(places.min(0).unsigned_abs());
    let mut whole = format!("{digits:0>width$}{:0<zeros$}", "", width = after.saturating_add(1));
    if after == 0 {
        return whole;
    }
    let fraction = whole.split_off(whole.len().saturating_sub(after));
    format!("{whole}.{fraction}")
}

/// DECIMAL の文字列。
///
/// # 契約
/// - 後: 小数点の後の終わりの 0 は除き、0 は符号を付けない @test(sake::guests vardec::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[must_use]
pub fn decimal(value: Decimal) -> String {
    let mut text = pointed(&value.value.to_string(), value.scale.cast_signed());
    if value.scale != 0 {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if value.negative && value.value != 0 { format!("-{text}") } else { text }
}
