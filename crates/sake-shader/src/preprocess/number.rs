//! 誤りの文と `#pragma def` に書く数。

use core::num::{ParseFloatError, ParseIntError};

use sake_cpu::alu::low32;
use sake_mem::guest::host_len;

use sake_num::{Absent, OrAbsent as _};
use super::scan::{Integer, Radix};

/// 整数 `value` の、誤りの文に出る形。
///
/// # 契約
/// - 後: 10 進は符号のある数、他は符号の無い数。32 ビットに収まれば `l` か `ul`、収まらなければ 10 進は何も付けず、他は `u64` を付ける @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
pub(super) fn integer(value: &Integer) -> String {
    match (u32::try_from(value.value), value.unsigned) {
        (Ok(short), false) => format!("{}l", short.cast_signed()),
        (Ok(short), true) => format!("{short}ul"),
        (Err(_), _) if value.radix == Radix::Decimal => value.value.cast_signed().to_string(),
        (Err(_), _) => format!("{}u64", value.value),
    }
}

/// 整数 `value` の、`#pragma def` での値。
///
/// # 契約
/// - 後: [`integer`] の文の数と同じ値 @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
pub(super) fn real(value: &Integer) -> f64 {
    match (u32::try_from(value.value), value.unsigned) {
        (Ok(short), false) => f64::from(short.cast_signed()),
        (Ok(short), true) => f64::from(short),
        (Err(_), _) if value.radix == Radix::Decimal && value.value > i64::MAX.unsigned_abs() => -wide(value.value.wrapping_neg()),
        (Err(_), _) => wide(value.value),
    }
}

/// 64 ビットの数 `value` に最も近い値。
fn wide(value: u64) -> f64 {
    f64::from(low32(value >> 32)) * 4_294_967_296.0 + f64::from(low32(value))
}

/// 小数の字句 `bytes` の値と、型の 1 字。
///
/// # 契約
/// - 後: 最も近い倍精度の値。`1.#IND` は負の、`1.#QNAN` は正の非数 @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の字句でなければ 0
#[must_use]
pub fn parse(bytes: &[u8]) -> (f64, Option<char>) {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if let Some(named) = text.strip_prefix("1.#") {
        let (value, rest) = if let Some(rest) = named.strip_prefix("inf") {
            (f64::INFINITY, rest)
        } else if let Some(rest) = named.strip_prefix("ind") {
            (-f64::NAN, rest)
        } else {
            (f64::NAN, named.strip_prefix("qnan").or_else(|| named.strip_prefix("snan")).absent(Absent::NotFound, ""))
        };
        return (value, rest.chars().next());
    }
    let digits = text.trim_end_matches(['f', 'h', 'l']);
    let value = match digits.parse() {
        Ok(value) => value,
        Err(ParseFloatError { .. }) => 0.0,
    };
    (value, text.strip_prefix(digits).and_then(|suffix| suffix.chars().next()))
}

/// 小数の字句 `bytes` の、誤りの文に出る形。
///
/// # 契約
/// - 後: [`general`] の形と、小文字の型 @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の字句でなければ 0
pub(super) fn float(bytes: &[u8]) -> String {
    let (value, suffix) = parse(bytes);
    format!("{}{}", general(value), suffix.map(|suffix| suffix.to_string()).absent_with(Absent::Omitted, String::new))
}

/// C のランタイムの `%g` の形。
///
/// # 契約
/// - 後: 有効 6 桁で、終わりの 0 を除き、指数は 3 桁。無限大と非数は `1.#INF`・`1.#QNAN`・`-1.#IND` @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
pub(super) fn general(value: f64) -> String {
    let sign = if value.is_sign_negative() { "-" } else { "" };
    if value.is_nan() {
        return if value.is_sign_negative() { "-1.#IND".to_owned() } else { "1.#QNAN".to_owned() };
    }
    if value.is_infinite() {
        return format!("{sign}1.#INF");
    }
    // 長い桁を出してから 7 桁目で丸める。ちょうど半分なら偶数にする。
    let long = format!("{:.40e}", value.abs());
    let (digits, exponent) = long.split_once('e').absent(Absent::NotFound, (&long, "0"));
    let mut exponent: i32 = match exponent.parse() {
        Ok(exponent) => exponent,
        Err(ParseIntError { .. }) => 0,
    };
    let digits: Vec<u8> = digits.bytes().filter(u8::is_ascii_digit).collect();
    let rest = digits.get(6..).absent_default(Absent::PastEnd);
    let half = rest.first() == Some(&b'5') && rest.iter().skip(1).all(|&digit| digit == b'0');
    let odd = digits.get(5).is_some_and(|digit| digit % 2 == 1);
    let round = u32::from(if half { odd } else { rest.first() >= Some(&b'5') });
    let mut kept = digits.iter().take(6).fold(0u32, |kept, &digit| kept.wrapping_mul(10).wrapping_add(u32::from(digit.wrapping_sub(b'0')))).wrapping_add(round);
    if kept == 1_000_000 {
        kept = 100_000;
        exponent = exponent.wrapping_add(1);
    }
    let digits = format!("{kept:06}");
    let trimmed = |text: &str| if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text.to_owned() };
    if (-4..6).contains(&exponent) {
        let point = host_len(exponent.wrapping_add(1).max(0).unsigned_abs());
        let zeros = host_len(exponent.wrapping_add(1).min(0).unsigned_abs());
        let (whole, part) = digits.split_at(point.min(digits.len()));
        let whole = if whole.is_empty() { "0" } else { whole };
        return format!("{sign}{}", trimmed(&format!("{whole}.{}{part}", "0".repeat(zeros))));
    }
    let (whole, part) = digits.split_at(1);
    let direction = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}e{direction}{:03}", trimmed(&format!("{whole}.{part}")), exponent.unsigned_abs())
}

/// 整数の字句 `bytes` の、32 ビットの値と、符号の無い数か。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 値と、`u` の付いた数か @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数の字句でなければ 0
#[flux_rs::spec(fn(&[u8]) -> Option<(u32, bool)>)]
#[must_use]
pub fn whole(bytes: &[u8]) -> Option<(u32, bool)> {
    let value = super::scan::value(bytes);
    u32::try_from(value.value).ok().map(|short| (short, value.unsigned))
}
