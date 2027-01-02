//! 有限の非負の `double` の `%f`・`%e`・`%g`。
//!
//! Rust の書式は、精度を指定すれば二進の値の正確な展開を偶数への丸めで切るので、それを C の形に直す。

/// Rust の書式の受け付ける精度の上限より小さい、扱う精度の上限。`double` の正確な展開は 1,100 桁に収まる。
const MOST: usize = 4096;

/// `1.234e5` の形を、仮数と指数に分ける。
fn parts(value: f64, digits: usize) -> Option<(String, i32)> {
    let text = format!("{value:.digits$e}");
    let (mantissa, exponent) = text.split_once('e')?;
    Some((mantissa.to_owned(), exponent.parse().ok()?))
}

/// C の指数の形 (`e+05`、二桁以上)。
fn exponent(out: &mut String, exponent: i32, upper: bool) {
    out.push(if upper { 'E' } else { 'e' });
    out.push(if exponent < 0 { '-' } else { '+' });
    let magnitude = exponent.unsigned_abs();
    if magnitude < 10 {
        out.push('0');
    }
    out.push_str(&magnitude.to_string());
}

/// `%g` の、末尾の 0 と小数点を落とす。
fn trim(text: &str) -> String {
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text.to_owned() }
}

/// `%f` の本体。
fn fixed(value: f64, precision: usize, alternate: bool) -> String {
    let mut text = format!("{value:.precision$}");
    if alternate && precision == 0 {
        text.push('.');
    }
    text
}

/// `%e` の仮数と指数。
fn scientific(value: f64, precision: usize, alternate: bool) -> Option<(String, i32)> {
    let (mut mantissa, power) = parts(value, precision)?;
    if alternate && precision == 0 {
        mantissa.push('.');
    }
    Some((mantissa, power))
}

/// `value` (有限で非負) の本体。`kind` は `f`・`e`・`g`。精度が [`MOST`] より大きければ `None`。
pub(super) fn finite(value: f64, kind: u8, precision: usize, alternate: bool, upper: bool) -> Option<Vec<u8>> {
    if precision > MOST {
        return None;
    }
    let text = match kind {
        b'f' => fixed(value, precision, alternate),
        b'e' => {
            let (mut text, power) = scientific(value, precision, alternate)?;
            exponent(&mut text, power, upper);
            text
        }
        _ => {
            // 有効な桁の数 P (0 は 1)。丸めた後の指数 X が -4 <= X < P なら %f、そうでなければ %e
            let significant = precision.max(1);
            let (_, power) = parts(value, significant.saturating_sub(1))?;
            let below = i32::try_from(significant).ok()?;
            if power < below && power >= -4 {
                let places = usize::try_from(below.saturating_sub(1).saturating_sub(power)).ok()?;
                let text = fixed(value, places, alternate);
                if alternate { text } else { trim(&text) }
            } else {
                let (mantissa, power) = scientific(value, significant.saturating_sub(1), alternate)?;
                let mut text = if alternate { mantissa } else { trim(&mantissa) };
                exponent(&mut text, power, upper);
                text
            }
        }
    };
    Some(text.into_bytes())
}

/// `%.{precision}g` で書いた `value`。
///
/// # 契約
/// - 後: [`super::format`] の `%g` と同じ文字 @test(general_is_percent_g)
pub(crate) fn general(value: f64, precision: usize) -> Option<String> {
    let sign = if value.is_sign_negative() && !value.is_nan() { "-" } else { "" };
    let body = if value.is_finite() {
        String::from_utf8(finite(value.abs(), b'g', precision, false, false)?).ok()?
    } else if value.is_nan() {
        "nan".to_owned()
    } else {
        "inf".to_owned()
    };
    Some(format!("{sign}{body}"))
}
