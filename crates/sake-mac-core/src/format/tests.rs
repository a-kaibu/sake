//! 整数は桁を一つずつ数える書き方と、小数は二進の値の正確な十進の展開と比べる。

use std::collections::VecDeque;

use proptest::prelude::*;

use super::{Arguments, Unformatted, format, foundation, mac_roman};

#[derive(Default)]
struct Given {
    integers: VecDeque<u64>,
    doubles: VecDeque<u64>,
    text: Vec<u8>,
}

impl Arguments for Given {
    fn integer(&mut self) -> Option<u64> {
        self.integers.pop_front()
    }

    fn double(&mut self) -> Option<u64> {
        self.doubles.pop_front()
    }

    fn string(&mut self, at: u64, most: usize) -> Option<Vec<u8>> {
        let rest = self.text.get(usize::try_from(at).ok()?.checked_sub(1)?..)?;
        Some(rest.iter().copied().take_while(|byte| *byte != 0).take(most).collect())
    }

    fn object(&mut self, at: u64) -> Option<Vec<u8>> {
        self.string(at, usize::MAX)
    }
}

fn one(spec: &str, integers: &[u64], doubles: &[f64]) -> Result<String, Unformatted> {
    let mut given = Given { integers: integers.iter().copied().collect(), doubles: doubles.iter().map(|value| value.to_bits()).collect(), text: b"hello".to_vec() };
    format(spec.as_bytes(), &mut given).map(|out| String::from_utf8(out.bytes).unwrap())
}

fn made(spec: &str, integers: &[u64], text: &[u8]) -> Result<String, Unformatted> {
    let mut given = Given { integers: integers.iter().copied().collect(), doubles: VecDeque::new(), text: text.to_vec() };
    foundation(spec.as_bytes(), &mut given).map(|out| String::from_utf8(out).unwrap())
}

#[test]
fn foundation_reads_bytes_as_mac_roman() {
    let text = b"\x80\x81";
    assert_eq!(made("é[%3s][%-3s][%.1s]", &[1, 1, 1], text).as_deref(), Ok("é[ ÄÅ][ÄÅ ][Ä]"));
    assert_eq!(made("[%c][%3c][%-3c]", &[0xE9, 0xE9, 0xE9], b"").as_deref(), Ok("[é][  È][È  ]"));
    assert_eq!(made("a%cb", &[0], b"").as_deref(), Ok("ab"));
    assert_eq!(made("[%5@][%.1@][%@]", &[1, 1, 0], b"ab").as_deref(), Ok("[ab][ab][(null)]"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_c_string_is_decoded_byte_by_byte(bytes in prop::collection::vec(1_u8.., 0..32)) {
        let mut given = Given { integers: std::iter::once(1).collect(), doubles: VecDeque::new(), text: bytes.clone() };
        let out = foundation(b"%s", &mut given).map(|out| String::from_utf8(out).unwrap());
        let expected: String = bytes.iter().copied().map(mac_roman::decode).collect();
        prop_assert_eq!(out, Ok(expected));
    }

    #[test]
    fn ascii_is_its_own_mac_roman(byte in any::<u8>()) {
        let decoded = mac_roman::decode(byte);
        prop_assert_eq!(decoded.is_ascii(), byte.is_ascii());
    }
}

#[test]
fn what_foundation_was_not_seen_to_do_is_refused() {
    for spec in ["%*@", "%l@", "%3c"] {
        assert_eq!(made(spec, &[0, 0], b""), Err(Unformatted::Directive), "{spec}");
    }
    assert_eq!(one("%@", &[1], &[]), Err(Unformatted::Directive));
}

#[test]
fn the_forms_of_c() {
    let cases: [(&str, &[u64], &str); 23] = [
        ("a%%b", &[], "a%b"),
        ("%d %i", &[0xFFFF_FFFF, 7], "-1 7"),
        ("%u", &[0xFFFF_FFFF], "4294967295"),
        ("%ld", &[u64::MAX], "-1"),
        ("%lld|%zu", &[1 << 63, u64::MAX], "-9223372036854775808|18446744073709551615"),
        ("%hhd %hu", &[0x180, 0x1_2345], "-128 9029"),
        ("[%5d][%-5d][%05d]", &[42, 42, 42], "[   42][42   ][00042]"),
        ("[%+d][% d][%+05d]", &[1, 1, 1], "[+1][ 1][+0001]"),
        ("[%.3d][%8.3d][%-8.3x]", &[7, 7, 10], "[007][     007][00a     ]"),
        ("[%.0d][%.0x]", &[0, 0], "[][]"),
        ("[%x][%X][%#x][%#X][%#x]", &[255, 255, 255, 255, 0], "[ff][FF][0xff][0XFF][0]"),
        ("[%o][%#o][%#o][%#.3o]", &[8, 8, 0, 8], "[10][010][0][010]"),
        ("[%#06x]", &[1], "[0x0001]"),
        ("[%c%c]", &[65, 0x142], "[AB]"),
        ("[%3c][%-3c]", &[65, 66], "[  A][B  ]"),
        ("[%s]", &[1], "[hello]"),
        ("[%.2s][%7.2s][%-4s]", &[1, 2, 3], "[he][     el][llo ]"),
        ("[%s][%.3s]", &[0, 0], "[(null)][(nu]"),
        ("[%p][%p]", &[0x1000, 0], "[0x1000][0x0]"),
        ("[%*d][%*d]", &[4, 1, 0xFFFF_FFFC, 2], "[   1][2   ]"),
        ("[%.*d][%.*d]", &[3, 1, 0xFFFF_FFFF, 2], "[001][2]"),
        ("[%08.3d]", &[7], "[     007]"),
        ("[%5%]", &[], "[%5%]"),
    ];
    for (spec, integers, expected) in cases {
        // (`%5%` は変換でないので扱わない)
        let expected = if spec == "[%5%]" { Err(Unformatted::Directive) } else { Ok(expected.to_owned()) };
        assert_eq!(one(spec, integers, &[]), expected, "{spec}");
    }
}

#[test]
fn the_forms_of_floating_point() {
    let cases: [(&str, f64, &str); 23] = [
        ("%f", 1.5, "1.500000"),
        ("%.0f %", 2.5, "2"),
        ("%.0f", 3.5, "4"),
        ("%#.0f", 1.0, "1."),
        ("%.2f", -0.0, "-0.00"),
        ("%+.1f", 0.25, "+0.2"),
        ("%08.2f", -1.5, "-0001.50"),
        ("%e", 12345.678, "1.234568e+04"),
        ("%.2E", 0.000_123, "1.23E-04"),
        ("%.0e", 25.0, "2e+01"),
        ("%e", 1e100, "1.000000e+100"),
        ("%g", 100_000.0, "100000"),
        ("%g", 1_000_000.0, "1e+06"),
        ("%g", 0.0001, "0.0001"),
        ("%g", 0.000_01, "1e-05"),
        ("%#g", 1.5, "1.50000"),
        ("%.3g", 9.9999, "10"),
        ("%G", 1e-10, "1E-10"),
        ("%5f|", f64::INFINITY, "  inf|"),
        ("%F", f64::NAN, "NAN"),
        ("%05f", f64::INFINITY, "  inf"),
        ("%.0g", 0.5, "0.5"),
        ("%.0g", 25.0, "2e+01"),
    ];
    for (spec, value, expected) in cases {
        let spec = spec.trim_end_matches(" %");
        assert_eq!(one(spec, &[], &[value]), Ok(expected.to_owned()), "{spec} {value}");
    }
}

#[test]
fn what_cannot_be_formatted_is_refused() {
    for spec in ["%n", "%ls", "%lc", "%Lf", "%a", "%1$d", "%y", "%", "%5"] {
        assert_eq!(one(spec, &[1, 1], &[1.0]), Err(Unformatted::Directive), "{spec}");
    }
    for spec in ["%d", "%s", "%*d", "%.*s", "%f"] {
        assert_eq!(one(spec, &[], &[]), Err(Unformatted::Argument), "{spec}");
    }
    for spec in ["%9999999d", "%.9999999d", "%.5000f"] {
        assert_eq!(one(spec, &[1], &[1.0]), Err(Unformatted::Long), "{spec}");
    }
}

#[test]
fn the_longest_that_is_written() {
    let limit = super::LIMIT;
    for (spec, integers) in [(format!("%{limit}d"), vec![1]), ("%*d".to_owned(), vec![u64::try_from(limit).unwrap(), 1])] {
        assert_eq!(one(&spec, &integers, &[]).map(|out| out.len()), Ok(limit), "{spec}");
        assert_eq!(one(&format!("{spec}x"), &integers, &[]), Err(Unformatted::Long), "{spec}x");
    }
    assert_eq!(one("%.4096f", &[], &[1.0]).map(|out| out.len()), Ok(4098));
    assert_eq!(one("%.4097f", &[], &[1.0]), Err(Unformatted::Long));
}

#[test]
fn a_string_is_handed_over_whole() {
    let mut given = Given { integers: [1, 1, 1].into(), doubles: [].into(), text: vec![b'a'; 100] };
    let out = format(b"0123456789abcdefgh%s|%40s|%-40.20s.", &mut given).unwrap();
    let lengths: Vec<usize> = out.pieces().iter().map(|piece| piece.len()).collect();
    assert_eq!(lengths, [16, 2, 100, 1, 100, 1, 20, 16, 5]);
    assert_eq!(out.pieces().concat(), out.bytes);
}

/// `value` の正確な十進の展開: 整数部の桁と小数部の桁。
fn expansion(value: f64) -> (Vec<u8>, Vec<u8>) {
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
fn rounded(value: f64, places: usize) -> String {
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
fn padded(sign: &str, body: &str, left: bool, zero: bool, width: usize) -> String {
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

fn double() -> impl Strategy<Value = f64> {
    prop_oneof![
        any::<u64>().prop_map(f64::from_bits).prop_filter("有限", |value| value.is_finite()),
        // 丸めの境目に当たる、二進で正確な小数
        (0..100_000_u32, 0..12_u32).prop_map(|(top, power)| f64::from(top) / f64::from(1_u32 << power)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn integers_match_a_slow_formatting(value in any::<i64>(), width in 0..30_usize, left in any::<bool>(), zero in any::<bool>(), plus in any::<bool>()) {
        let spec = format!("%{}{}{}{width}ld", if left { "-" } else { "" }, if zero { "0" } else { "" }, if plus { "+" } else { "" });
        let sign = if value < 0 { "-" } else if plus { "+" } else { "" };
        let expected = padded(sign, &value.unsigned_abs().to_string(), left, zero, width);
        prop_assert_eq!(one(&spec, &[value.cast_unsigned()], &[]), Ok(expected));
    }

    #[test]
    fn fixed_matches_the_exact_expansion(value in double(), places in 0..20_usize) {
        let sign = if value.is_sign_negative() { "-" } else { "" };
        let expected = format!("{sign}{}", rounded(value.abs(), places));
        prop_assert_eq!(one(&format!("%.{places}f"), &[], &[value]), Ok(expected));
    }

    /// `%e` は、有効な桁で丸めた展開。
    #[test]
    fn scientific_matches_the_exact_expansion(value in double(), places in 0..20_usize) {
        let (whole, fraction) = expansion(value.abs());
        let mut digits: Vec<u8> = whole.iter().chain(&fraction).copied().collect();
        let leading = digits.iter().position(|digit| *digit != 0);
        let mut power = leading.map_or(0, |leading| i64::try_from(whole.len()).unwrap().saturating_sub(1).saturating_sub(i64::try_from(leading).unwrap()));
        digits.drain(..leading.unwrap_or(0));
        digits.resize(digits.len().max(places.saturating_add(2)), 0);
        let kept = places.saturating_add(1);
        let first = digits.get(kept).copied().unwrap();
        let more = digits.iter().skip(kept.saturating_add(1)).any(|digit| *digit != 0);
        digits.truncate(kept);
        if first > 5 || (first == 5 && (more || digits.last().unwrap() % 2 == 1)) {
            let mut at = kept;
            loop {
                if at == 0 {
                    digits.insert(0, 1);
                    digits.truncate(kept);
                    power = power.saturating_add(1);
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
        let mut mantissa: String = digits.iter().map(|digit| char::from(b'0'.saturating_add(*digit))).collect();
        if places > 0 {
            mantissa.insert(1, '.');
        }
        let sign = if value.is_sign_negative() { "-" } else { "" };
        let exponent_sign = if power < 0 { '-' } else { '+' };
        let expected = format!("{sign}{mantissa}e{exponent_sign}{:02}", power.unsigned_abs());
        prop_assert_eq!(one(&format!("%.{places}e"), &[], &[value]), Ok(expected));
    }

    /// どんな書式でも、書くか断るかで終わる。
    #[test]
    fn any_format_ends(spec in prop::collection::vec(prop::sample::select(b"%-+ #0123456789.*hlzdiuoxXcspfeg$n".to_vec()), 0..24), integers in prop::collection::vec(any::<u64>(), 0..8)) {
        let mut given = Given { integers: integers.into_iter().collect(), doubles: [1.5_f64.to_bits()].into(), text: b"abc".to_vec() };
        let out = format(&spec, &mut given);
        prop_assert!(out.map_or(true, |out| out.bytes.len() <= super::LIMIT && out.pieces().concat() == out.bytes));
    }
}
