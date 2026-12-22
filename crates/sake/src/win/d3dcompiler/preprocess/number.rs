//! 誤りの文と `#pragma def` に書く数。

use super::scan::{Integer, Radix};

/// 整数 `value` の、誤りの文に出る形。
///
/// # 契約
/// - 後: 10 進は符号のある数、他は符号の無い数。32 ビットに収まれば `l` か `ul`、収まらなければ 10 進は何も付けず、他は `u64` を付ける @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(&Integer) -> String)]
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
#[flux_rs::spec(fn(&Integer) -> f64)]
pub(super) fn real(value: &Integer) -> f64 {
    match (u32::try_from(value.value), value.unsigned) {
        (Ok(short), false) => f64::from(short.cast_signed()),
        (Ok(short), true) => f64::from(short),
        (Err(_), _) if value.radix == Radix::Decimal && value.value > i64::MAX.unsigned_abs() => -wide(value.value.wrapping_neg()),
        (Err(_), _) => wide(value.value),
    }
}

/// 64 ビットの数 `value` に最も近い値。
///
/// # 契約
/// - 後: 上と下の 32 ビットは正確なので、丸めは足すときの 1 回だけ
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u64) -> f64)]
fn wide(value: u64) -> f64 {
    let (low, high) = split(value);
    f64::from(high) * 4_294_967_296.0 + f64::from(low)
}

/// 64 ビットの数の下と上の 32 ビット。
///
/// # 契約
/// - 後: 下と上の語
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u64) -> (u32, u32))]
const fn split(value: u64) -> (u32, u32) {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]))
}

/// 小数の字句 `bytes` の値と、型の 1 字。
///
/// # 契約
/// - 後: 最も近い倍精度の値。`1.#IND` は負の、`1.#QNAN` は正の非数 @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の字句でなければ 0
#[flux_rs::spec(fn(&[u8]) -> (f64, Option<char>))]
pub(super) fn parse(bytes: &[u8]) -> (f64, Option<char>) {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if let Some(named) = text.strip_prefix("1.#") {
        let (value, rest) = if let Some(rest) = named.strip_prefix("inf") {
            (f64::INFINITY, rest)
        } else if let Some(rest) = named.strip_prefix("ind") {
            (-f64::NAN, rest)
        } else {
            (f64::NAN, named.strip_prefix("qnan").or_else(|| named.strip_prefix("snan")).unwrap_or(""))
        };
        return (value, rest.chars().next());
    }
    let digits = text.trim_end_matches(['f', 'h', 'l']);
    (digits.parse().unwrap_or(0.0), text.strip_prefix(digits).and_then(|suffix| suffix.chars().next()))
}

/// 小数の字句 `bytes` の、誤りの文に出る形。
///
/// # 契約
/// - 後: [`general`] の形と、小文字の型 @test(sake::guests d3dpretok::the_default_host_matches_windows)
///
/// 篩型で絞らない: 小数の字句でなければ 0
#[flux_rs::spec(fn(&[u8]) -> String)]
pub(super) fn float(bytes: &[u8]) -> String {
    let (value, suffix) = parse(bytes);
    format!("{}{}", general(value), suffix.map_or_else(String::new, |suffix| suffix.to_string()))
}

/// C のランタイムの `%g` の形。
///
/// # 契約
/// - 後: 有効 6 桁で、終わりの 0 を除き、指数は 3 桁。無限大と非数は `1.#INF`・`1.#QNAN`・`-1.#IND` @test(sake::guests d3dpreprag::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(f64) -> String)]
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
    let (digits, exponent) = long.split_once('e').unwrap_or((&long, "0"));
    let mut exponent: i32 = exponent.parse().unwrap_or(0);
    let digits: Vec<u8> = digits.bytes().filter(u8::is_ascii_digit).collect();
    let rest = digits.get(6..).unwrap_or_default();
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
        let point = usize::try_from(exponent.wrapping_add(1)).unwrap_or(0);
        let zeros = usize::try_from(exponent.wrapping_add(1).wrapping_neg()).unwrap_or(0);
        let (whole, part) = digits.split_at(point.min(digits.len()));
        let whole = if whole.is_empty() { "0" } else { whole };
        return format!("{sign}{}", trimmed(&format!("{whole}.{}{part}", "0".repeat(zeros))));
    }
    let (whole, part) = digits.split_at(1);
    let direction = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{}e{direction}{:03}", trimmed(&format!("{whole}.{part}")), exponent.unsigned_abs())
}
