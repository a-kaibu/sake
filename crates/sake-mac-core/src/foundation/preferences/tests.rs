//! `NSUserDefaults` の計算の試験。

use proptest::prelude::*;

use super::{Domains, integer, real, truth};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 実機の記録の、文字列ごとの `boolForKey:`・`integerForKey:`・`doubleForKey:` の行。
const RECORD: &str = include_str!("../../../../../guest/mac/golden/appkit-defaults.stdout");

/// 記録の源の、同じ順の文字列。
const TEXTS: [&str; 47] = [
    "1", "0", "2", "-1", "01", " 1", "1 ", "yes", "Yes", "TRUE", "True", "y", "Y", "t", "T", "n", "NO", "false", "YES ", " YES",
    "yesterday", "on", "42", "+5", " 42", "42 ", "42abc", "0x10", "1e3", "-0", ".5", "+.5", "1.", "nan", "inf", "Infinity", "0x1p3",
    "9223372036854775807", "9223372036854775808", "-9223372036854775809", "", "\t8", "\n8", "1,5", "1.0", "- 1", "--1",
];

#[test]
fn strings_read_as_recorded() {
    let lines: Vec<&str> = RECORD.split("text ").skip(1).collect();
    assert_eq!(lines.len(), TEXTS.len());
    for (line, text) in lines.iter().zip(TEXTS) {
        let units = units(text);
        let (_, answers) = line.rsplit_once("] ").unwrap();
        let mut words = answers.split_whitespace();
        let mut value = |name: &str| {
            assert_eq!(words.next(), Some(name));
            words.next().unwrap().to_owned()
        };
        assert_eq!(truth(&units).map(u8::from), value("bool").parse().ok(), "{text:?}");
        assert_eq!(integer(&units), value("integer").parse().ok(), "{text:?}");
        let float: f32 = value("float").parse().unwrap();
        let double: f64 = value("double").parse().unwrap();
        let read = real(&units).unwrap();
        assert_eq!(read.parse::<f32>().unwrap().to_bits(), float.to_bits(), "{text:?}");
        assert_eq!(read.parse::<f64>().unwrap().to_bits(), double.to_bits(), "{text:?}");
    }
}

proptest! {
    #[test]
    fn whole_numbers_are_clamped(value: i64) {
        let expected = i32::try_from(value).map_or(if value < 0 { i64::from(i32::MIN) } else { i64::from(i32::MAX) }, i64::from);
        prop_assert_eq!(integer(&units(&value.to_string())), Some(expected));
    }

    #[test]
    fn written_reals_are_read_whole(value in any::<f64>().prop_filter("finite", |value| value.is_finite()), tail in "[ a-df-z]{0,4}") {
        let text = format!("{value:e}{tail}");
        prop_assert_eq!(real(&units(&text)).and_then(|read| read.parse::<f64>().ok()).map(f64::to_bits), Some(value.to_bits()));
    }

    #[test]
    fn set_values_cover_registered_ones(steps in proptest::collection::vec((0_u8..4, 0_u16..3, any::<u8>()), 0..40)) {
        let mut domains = Domains::default();
        // (モデル: 順に並べた記録から、鍵の最後の値を探す)
        let mut set: Vec<(u16, u8)> = Vec::new();
        let mut registered: Vec<(u16, u8)> = Vec::new();
        for (what, key, value) in steps {
            let find = |list: &[(u16, u8)]| list.iter().find(|(at, _)| *at == key).map(|(_, value)| *value);
            match what {
                0 => {
                    prop_assert_eq!(domains.set(vec![key], value), find(&set));
                    set.retain(|(at, _)| *at != key);
                    set.push((key, value));
                }
                1 => {
                    prop_assert_eq!(domains.register(vec![key], value), find(&registered));
                    registered.retain(|(at, _)| *at != key);
                    registered.push((key, value));
                }
                2 => {
                    prop_assert_eq!(domains.remove(&[key]), find(&set));
                    set.retain(|(at, _)| *at != key);
                }
                _ => prop_assert_eq!(domains.get(&[key]), find(&set).or_else(|| find(&registered))),
            }
        }
    }
}
