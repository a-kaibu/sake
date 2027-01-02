//! 数と通貨の書式の決まり (kernel32 の `GetNumberFormat`・`GetCurrencyFormat` の Ex・W・A)。呼び出しは [`calls`]。
//!
//! Windows の CI で測った規則 (guest/numfmt.golden):
//!
//! - 値は、先頭に `-` を一つ、数字、`.` を一つ、数字の順で、どれも省ける (空の値は 0)。他の文字があれば
//!   ERROR_INVALID_PARAMETER。
//! - 小数は、書式の桁数へ四捨五入 (絶対値の切り上げ) する。丸めた値が 0 なら符号を付けない。
//! - 桁区切りの `Grouping` は十進の各桁を上の位から読んだ組の大きさで、最後が 0 なら最後の組を繰り返さず、他は繰り返す。

pub mod calls;
pub mod cases;
#[cfg(kani)]
mod proofs;
pub mod styles;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

pub use self::styles::{Currency, Number, Style, currency_of, number_of};

/// 値の文字列を分けたもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    negative: bool,
    /// 整数の部の数字 (0 から 9)。先頭の 0 は除く。
    integer: Vec<u8>,
    /// 小数の部の数字。
    fraction: Vec<u8>,
}

/// UTF-16 の値の文字列を読む。
///
/// # 契約
/// - 後: モジュールの説明の形なら分けた値、他は `None` @test(measured_values) @test(any_digits_parse)
#[must_use]
pub fn parse(text: &[u16]) -> Option<Value> {
    let (negative, rest) = match text.split_first() {
        Some((&0x2D, rest)) => (true, rest),
        _ => (false, text),
    };
    let mut integer: Vec<u8> = Vec::new();
    let mut fraction: Vec<u8> = Vec::new();
    let mut dotted = false;
    for &unit in rest {
        if unit == u16::from(b'.') && !dotted {
            dotted = true;
            continue;
        }
        let digit = u8::try_from(unit).ok()?.checked_sub(b'0').filter(|&digit| digit <= 9)?;
        if dotted {
            fraction.push(digit);
        } else if !integer.is_empty() || digit != 0 {
            integer.push(digit);
        }
    }
    Some(Value { negative, integer, fraction })
}

/// `places` 桁へ四捨五入した整数の部と小数の部の数字と、0 でないか。
///
/// # 契約
/// - 後: 小数は `places` 桁、整数の部は先頭の 0 の無い数字 @test(measured_values) @test(rounding_keeps_the_places)
fn rounded(value: &Value, places: usize) -> (Vec<u8>, Vec<u8>) {
    let mut digits: Vec<u8> = value.integer.iter().copied().chain(value.fraction.iter().copied().chain(core::iter::repeat(0)).take(places)).collect();
    let mut carry = value.fraction.get(places).is_some_and(|&next| next >= 5);
    for digit in digits.iter_mut().rev() {
        if !carry {
            break;
        }
        carry = *digit == 9;
        *digit = if carry { 0 } else { digit.saturating_add(1) };
    }
    if carry {
        digits.insert(0, 1);
    }
    let split = digits.len().saturating_sub(places);
    let fraction = digits.split_off(split);
    (digits, fraction)
}

/// `Grouping` の値の、下の位からの組の大きさと、最後の組を繰り返すか。
fn groups(grouping: u32) -> (Vec<usize>, bool) {
    let mut sizes: Vec<usize> = Vec::new();
    let mut rest = grouping;
    while rest != 0 {
        sizes.insert(0, sake_num::host_len(rest % 10));
        rest /= 10;
    }
    match sizes.last() {
        Some(0) => {
            sizes.pop();
            (sizes, false)
        }
        _ => (sizes, true),
    }
}

/// 整数の部の数字を `grouping` の組に区切る。下の位から組を作る。
///
/// # 契約
/// - 後: 区切りを除けば元の数字 @test(measured_groupings) @test(grouping_keeps_the_digits)
fn grouped(digits: &[u8], grouping: u32, separator: &[u16]) -> Vec<u16> {
    let (sizes, repeats) = groups(grouping);
    let mut parts: Vec<&[u8]> = Vec::new();
    let mut rest = digits;
    let mut sizes = sizes.iter().copied().map(Some).chain(core::iter::once(None));
    let mut size = sizes.next().absent(Absent::PastEnd, None);
    while !rest.is_empty() {
        let Some(current) = size else { break };
        if rest.len() <= current {
            break;
        }
        let (high, low) = rest.split_at(rest.len().saturating_sub(current));
        parts.push(low);
        rest = high;
        match sizes.next().absent(Absent::PastEnd, None) {
            Some(next) => size = Some(next),
            None if repeats && current != 0 => {}
            None => size = None,
        }
    }
    parts.push(rest);
    let mut text: Vec<u16> = Vec::new();
    for (index, part) in parts.iter().rev().enumerate() {
        if index != 0 {
            text.extend_from_slice(separator);
        }
        text.extend(part.iter().map(|&digit| u16::from(b'0').saturating_add(u16::from(digit))));
    }
    text
}

/// 値の数字を書式の桁と区切りで並べたものと、丸めた値が負か。
fn digits_of(value: &Value, style: &Style) -> (Vec<u16>, bool) {
    let (integer, fraction) = rounded(value, sake_num::host_len(style.digits));
    let zero = integer.iter().chain(&fraction).all(|&digit| digit == 0);
    let mut text = grouped(&integer, style.grouping, &style.thousand);
    // 整数の部が 0 のとき、LeadingZero があるか小数の部が無ければ 0 を書く。
    if text.is_empty() && (style.leading_zero || fraction.is_empty()) {
        text.push(u16::from(b'0'));
    }
    if !fraction.is_empty() {
        text.extend_from_slice(&style.decimal);
        text.extend(fraction.iter().map(|&digit| u16::from(b'0').saturating_add(u16::from(digit))));
    }
    (text, value.negative && !zero)
}

/// 書式の並び `pattern` の `1` を数字に、`$` を記号に替える。
fn filled(pattern: &str, digits: &[u16], symbol: &[u16]) -> Vec<u16> {
    let mut text: Vec<u16> = Vec::new();
    for unit in pattern.encode_utf16() {
        match u8::try_from(unit) {
            Ok(b'1') => text.extend_from_slice(digits),
            Ok(b'$') => text.extend_from_slice(symbol),
            _ => text.push(unit),
        }
    }
    text
}

/// 数の負の並び (`NegativeOrder` の順)。
const NUMBER_NEGATIVE: [&str; 5] = ["(1)", "-1", "- 1", "1-", "1 -"];
/// 通貨の正の並び (`PositiveOrder` の順)。
const CURRENCY_POSITIVE: [&str; 4] = ["$1", "1$", "$ 1", "1 $"];
/// 通貨の負の並び (`NegativeOrder` の順)。
const CURRENCY_NEGATIVE: [&str; 16] = ["($1)", "-$1", "$-1", "$1-", "(1$)", "-1$", "1-$", "1$-", "-1 $", "-$ 1", "1 $-", "$ 1-", "$ -1", "1- $", "($ 1)", "(1 $)"];

/// 数の書式で値を書く。
///
/// # 契約
/// - 拒む: 無い並びの番号は `None`
/// - 後: 負なら [`NUMBER_NEGATIVE`] の並び、他は数字 @test(measured_values) @test(measured_orders)
#[must_use]
pub fn write_number(value: &Value, format: &Number) -> Option<Vec<u16>> {
    let (digits, negative) = digits_of(value, &format.style);
    let pattern = if negative { NUMBER_NEGATIVE.get(sake_num::host_len(format.negative))? } else { "1" };
    Some(filled(pattern, &digits, &[]))
}

/// 通貨の書式で値を書く。
///
/// # 契約
/// - 拒む: 無い並びの番号は `None`
/// - 後: 負なら [`CURRENCY_NEGATIVE`]、他は [`CURRENCY_POSITIVE`] の並び @test(measured_orders)
#[must_use]
pub fn write_currency(value: &Value, format: &Currency) -> Option<Vec<u16>> {
    let (digits, negative) = digits_of(value, &format.style);
    let pattern = if negative { CURRENCY_NEGATIVE.get(sake_num::host_len(format.negative))? } else { CURRENCY_POSITIVE.get(sake_num::host_len(format.positive))? };
    Some(filled(pattern, &digits, &format.symbol))
}
