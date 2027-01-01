use proptest::prelude::*;

use super::{Chord, Held, Named, Plain, Tapped};

fn tapped() -> impl Strategy<Value = (Tapped, String)> {
    prop_oneof![
        proptest::sample::select(Named::ALL.to_vec()).prop_map(|named| (Tapped::Named(named), named.name().to_owned())),
        "[a-z0-9]".prop_map(|text| {
            let plain = Plain::new(text.as_bytes()[0]).unwrap();
            (Tapped::Plain(plain), char::from(plain.letter()).to_string())
        }),
    ]
}

proptest! {
    /// 押すキーを前に付けた名前は、その組に読める。
    #[test]
    fn a_written_chord_reads_back((key, name) in tapped(), control: bool, shift: bool, alt: bool) {
        let mut text = String::new();
        for (held, prefix) in [(control, "ctrl+"), (shift, "shift+"), (alt, "alt+")] {
            if held {
                text.push_str(prefix);
            }
        }
        text.push_str(&name);
        prop_assert_eq!(text.parse(), Ok(Chord { held: Held { control, shift, alt }, key }));
    }

    /// 英小文字と数字のほかの文字のキーは無い。
    #[test]
    fn only_lowercase_letters_and_digits_are_plain_keys(letter: u8) {
        let plain = Plain::new(letter).map(Plain::letter);
        let expected = (letter.is_ascii_lowercase() || letter.is_ascii_digit()).then_some(letter);
        prop_assert_eq!(plain, expected);
    }
}

#[test]
fn repeated_or_unknown_modifiers_are_unreadable() {
    for text in ["", "ctrl+", "ctrl+ctrl+a", "meta+a", "A", "ab", "enter", "+a"] {
        assert!(text.parse::<Chord>().is_err(), "{text}");
    }
}
