//! 比べる相手: 二進の値の正確な十進の展開と、幅と旗の素直な当てはめ。

/// `value` の正確な十進の展開: 整数部の桁と小数部の桁。
pub(super) fn expansion(value: f64) -> (Vec<u8>, Vec<u8>) {
    let bits = value.to_bits();
    let exponent = i64::try_from((bits >> 52) & 0x7FF).unwrap();
    let fraction = bits & 0x000F_FFFF_FFFF_FFFF;
    let (mantissa, power) = if exponent == 0 { (fraction, -1074) } else { (fraction | 1 << 52, exponent.saturating_sub(1075)) };
    // 下の桁から並べた整数に、2 を掛けるか、5 を掛けて小数点をずらす (1/2 = 5/10)
    let mut digits: Vec<u8> = mantissa.to_string().bytes().rev().map(|digit| digit.saturating_sub(b'0')).collect();
    let factor: u8 = if power >= 0 { 2 } else { 5 };
    for _ in 0..power.unsigned_abs() {
        let mut carry = 0_u8;
        for digit in &mut digits {
            let product = digit.saturating_mul(factor).saturating_add(carry);
            *digit = product % 10;
            carry = product / 10;
        }
        if carry != 0 {
            digits.push(carry);
        }
    }
    let places = if power < 0 { usize::try_from(power.unsigned_abs()).unwrap() } else { 0 };
    digits.resize(digits.len().max(places.saturating_add(1)), 0);
    let fraction: Vec<u8> = digits.iter().take(places).rev().copied().collect();
    let whole: Vec<u8> = digits.iter().skip(places).rev().copied().collect();
    (whole, fraction)
}

/// 小数点以下 `places` 桁への、偶数への丸め。
pub(super) fn rounded(value: f64, places: usize) -> String {
    let (whole, fraction) = expansion(value);
    let mut digits: Vec<u8> = whole.clone();
    digits.extend(fraction.iter().copied().chain(std::iter::repeat(0)).take(places));
    let rest: Vec<u8> = fraction.iter().copied().skip(places).collect();
    let first = rest.first().copied().unwrap_or(0);
    let more = rest.iter().skip(1).any(|digit| *digit != 0);
    let odd = digits.last().is_some_and(|digit| digit % 2 == 1);
    if first > 5 || (first == 5 && (more || odd)) {
        let mut at = digits.len();
        loop {
            if at == 0 {
                digits.insert(0, 1);
                break;
            }
            at = at.saturating_sub(1);
            let digit = digits.get_mut(at).unwrap();
            if *digit == 9 {
                *digit = 0;
            } else {
                *digit = digit.saturating_add(1);
                break;
            }
        }
    }
    let point = digits.len().saturating_sub(places);
    let mut text: String = digits.iter().map(|digit| char::from(b'0'.saturating_add(*digit))).collect();
    if places > 0 {
        text.insert(point, '.');
    }
    text
}

/// 幅と旗の素直な当てはめ。
pub(super) fn padded(sign: &str, body: &str, left: bool, zero: bool, width: usize) -> String {
    let mut text = format!("{sign}{body}");
    while text.len() < width {
        if left {
            text.push(' ');
        } else if zero {
            text.insert(sign.len(), '0');
        } else {
            text.insert(0, ' ');
        }
    }
    text
}
