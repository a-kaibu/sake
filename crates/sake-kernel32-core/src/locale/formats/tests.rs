//! Windows で測った書式 (guest/numfmt.golden) と性質。

use proptest::prelude::*;

use super::{Currency, Number, currency_of, grouped, number_of, parse, rounded, write_currency, write_number};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn english() -> Number {
    number_of(0x409).expect("en-US")
}

fn written(text: &str, format: &Number) -> Option<Vec<u16>> {
    parse(&units(text)).and_then(|value| write_number(&value, format))
}

fn money(text: &str, format: &Currency) -> Option<Vec<u16>> {
    parse(&units(text)).and_then(|value| write_currency(&value, format))
}

#[test]
fn measured_values() {
    let cases = [
        ("1234567.891", Some("1,234,567.89")),
        ("-0.004", Some("0.00")),
        ("", Some("0.00")),
        ("-", Some("0.00")),
        (".", Some("0.00")),
        ("-.5", Some("-0.50")),
        ("9.999", Some("10.00")),
        ("99999.995", Some("100,000.00")),
        ("00012", Some("12.00")),
        ("+1", None),
        ("1-", None),
        ("1.2.3", None),
        ("1,000", None),
    ];
    for (text, expected) in cases {
        assert_eq!(written(text, &english()), expected.map(units), "{text}");
    }
}

#[test]
fn measured_groupings() {
    let cases = [(0, "1234567"), (1, "1,2,3,4,5,6,7"), (3, "1,234,567"), (9, "1234567"), (30, "1234,567"), (32, "12,34,567"), (320, "12,34,567"), (10, "123456,7"), (100, "123456,,7"), (4, "123,4567"), (310, "123,4,567"), (31, "1,2,3,4,567")];
    for (grouping, expected) in cases {
        let digits = [1, 2, 3, 4, 5, 6, 7];
        assert_eq!(grouped(&digits, grouping, &units(",")), units(expected), "{grouping}");
    }
}

#[test]
fn measured_orders() {
    let mut number = english();
    for (negative, expected) in ["(1.00)", "-1.00", "- 1.00", "1.00-", "1.00 -"].iter().enumerate() {
        number.negative = u32::try_from(negative).expect("番号");
        assert_eq!(written("-1", &number), Some(units(expected)));
    }
    number.negative = 5;
    assert_eq!(written("-1", &number), None);
    let mut currency = currency_of(0x409).expect("en-US");
    currency.negative = 15;
    assert_eq!(money("-1", &currency), Some(units("(1.00 $)")));
    currency.positive = 3;
    assert_eq!(money("1", &currency), Some(units("1.00 $")));
}

#[test]
fn measured_locales() {
    let cases = [(0x411, "-\u{a5}1,234,568"), (0x40C, "-1\u{202f}234\u{202f}567,89 \u{20ac}"), (0x416, "-R$ 1.234.567,89"), (0x804, "\u{a5}-1,234,567.89")];
    for (id, expected) in cases {
        let format = currency_of(id).expect("測った地域");
        assert_eq!(money("-1234567.891", &format), Some(units(expected)));
    }
    assert_eq!(number_of(0x1234), None);
}

proptest! {
    #[test]
    fn any_digits_parse(integer in "[0-9]{0,20}", fraction in "[0-9]{0,20}", negative in any::<bool>()) {
        let sign = if negative { "-" } else { "" };
        let text = format!("{sign}{integer}.{fraction}");
        prop_assert!(parse(&units(&text)).is_some());
    }

    #[test]
    fn rounding_keeps_the_places(integer in "[0-9]{0,12}", fraction in "[0-9]{0,12}", places in 0_usize..10) {
        let value = parse(&units(&format!("{integer}.{fraction}"))).expect("数字");
        let (whole, rest) = rounded(&value, places);
        prop_assert_eq!(rest.len(), places);
        prop_assert!(whole.first() != Some(&0));
    }

    #[test]
    fn grouping_keeps_the_digits(digits in proptest::collection::vec(0_u8..10, 0..20), grouping in any::<u32>()) {
        let text = grouped(&digits, grouping, &units(","));
        let kept: Vec<u8> = text.iter().filter(|&&unit| unit != u16::from(b',')).map(|&unit| u8::try_from(unit).unwrap_or(b'?').wrapping_sub(b'0')).collect();
        prop_assert_eq!(kept, digits);
    }

    #[test]
    fn money_keeps_the_symbol(value in 0_u32..1_000_000, id in proptest::sample::select(vec![0x7F_u32, 0x409, 0x411, 0x40C, 0x416, 0x804])) {
        let format = currency_of(id).expect("測った地域");
        let text = write_currency(&parse(&units(&value.to_string())).expect("数字"), &format).expect("並び");
        prop_assert!(text.windows(format.symbol.len()).any(|part| part == format.symbol));
    }
}
