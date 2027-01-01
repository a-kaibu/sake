use proptest::prelude::*;

use super::{MESSAGES, line, message};

proptest! {
    #[test]
    fn every_number_has_a_message(number: i32) {
        let got = message(number);
        let known = usize::try_from(number).is_ok_and(|at| at < MESSAGES.len());
        prop_assert_eq!(got.unknown, !known);
        if !known {
            prop_assert_eq!(got.text, format!("Unknown error: {number}").into_bytes());
        }
    }

    #[test]
    fn a_prefix_comes_before_the_message(prefix in prop::option::of("[a-z]{0,4}"), number in 0_i32..120) {
        let text = String::from_utf8(message(number).text).unwrap();
        let expected = match prefix.as_deref() {
            Some("") | None => format!("{text}\n"),
            Some(prefix) => format!("{prefix}: {text}\n"),
        };
        prop_assert_eq!(line(prefix.as_deref().map(str::as_bytes), &message(number)), expected.into_bytes());
    }
}

#[test]
fn a_message_never_overruns_its_buffer() {
    for number in [0, 2, 999, -1] {
        let message = super::message(number);
        for length in 0..40 {
            let short = message.text.len() >= length;
            let Some(copied) = super::copied(&message, length) else {
                assert!(short && message.unknown);
                continue;
            };
            assert!(copied.bytes.len() <= length);
            assert_eq!(copied.bytes.last().copied(), (length > 0).then_some(0));
            assert_eq!(copied.answer, if short { 34 } else if message.unknown { 22 } else { 0 });
        }
    }
}
