use proptest::prelude::*;

use super::{ALPHA, BLANK, CONTROL, DIGIT, GRAPH, HEXADECIMAL, LENGTH, LOWER, PRINTABLE, PUNCTUATION, SPACE, TYPES, UPPER, kind, locale};

proptest! {
    #[test]
    fn a_character_has_its_classes(byte: u8) {
        let got = kind(byte);
        let has = |class: u32| got & class != 0;
        prop_assert_eq!(has(ALPHA), byte.is_ascii_alphabetic());
        prop_assert_eq!(has(CONTROL), byte.is_ascii_control());
        prop_assert_eq!(has(DIGIT), byte.is_ascii_digit());
        prop_assert_eq!(has(GRAPH), byte.is_ascii_graphic());
        prop_assert_eq!(has(LOWER), byte.is_ascii_lowercase());
        prop_assert_eq!(has(UPPER), byte.is_ascii_uppercase());
        prop_assert_eq!(has(PUNCTUATION), byte.is_ascii_punctuation());
        prop_assert_eq!(has(HEXADECIMAL), byte.is_ascii_hexdigit());
        prop_assert_eq!(has(PRINTABLE), byte.is_ascii_graphic() || byte == b' ');
        prop_assert_eq!(has(BLANK), byte == b' ' || byte == b'\t');
        // (C の isspace は垂直タブも数える)
        prop_assert_eq!(has(SPACE), byte.is_ascii_whitespace() || byte == 11);
        let value = char::from(byte).to_digit(16).filter(|_| byte.is_ascii());
        prop_assert_eq!(got & 0xFF, value.unwrap_or(0));
    }

    #[test]
    fn the_locale_lays_out_its_tables(byte: u8) {
        let locale = locale();
        prop_assert_eq!(locale.len(), LENGTH);
        let word = |table: usize| {
            let at = TYPES.wrapping_add(table.wrapping_mul(1024)).wrapping_add(usize::from(byte).wrapping_mul(4));
            locale.get(at..).and_then(|rest| rest.first_chunk()).map(|bytes| u32::from_le_bytes(*bytes))
        };
        prop_assert_eq!(word(0), Some(kind(byte)));
        prop_assert_eq!(word(1), Some(u32::from(byte.to_ascii_lowercase())));
        prop_assert_eq!(word(2), Some(u32::from(byte.to_ascii_uppercase())));
    }
}

proptest::proptest! {
    #[test]
    fn only_capitals_are_lowered(c: i32) {
        let capital = (i32::from(b'A')..=i32::from(b'Z')).contains(&c);
        proptest::prop_assert_eq!(super::lowered(c), if capital { c.wrapping_add(32) } else { c });
    }

    #[test]
    fn only_small_letters_are_raised(c in proptest::prop_oneof![-3_i32..260, proptest::prelude::any::<i32>()]) {
        let small = (i32::from(b'a')..=i32::from(b'z')).contains(&c);
        proptest::prop_assert_eq!(super::raised(c), if small { c.wrapping_sub(32) } else { c });
    }
}
