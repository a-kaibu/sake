//! 見出しの間と Base64 の字の選び方の試験。Windows 実機との照合は sake の guest/crypt*.c の縦断試験。

use proptest::prelude::*;

use super::{STANDARD_TRY, URL_TRY, attempts, between_headers, copies_as_is, marked, plan, wide_bytes};
use crate::{BASE64, BASE64_URI, BINARY, PERCENT_ESCAPE, STRICT};

/// 二つの見出しが揃えばその間を、揃わなければ何も返さない。
#[test]
fn the_body_is_between_the_two_headers() {
    let whole = b"junk\n-----BEGIN X-----AQgP-----END Y-----tail";
    assert_eq!(between_headers(whole), Some((b"AQgP".as_slice(), 5)));
    for len in 0..whole.len().saturating_sub(b"tail".len()) {
        assert_eq!(between_headers(&whole[..len]), None, "{len}");
    }
}

/// 初めの印の字が、頼まれた字より先に決める。CRYPT_STRING_STRICT は頼まれた字だけで読む。
#[test]
fn the_first_mark_chooses_the_alphabet() {
    for flags in [BASE64, BASE64_URI] {
        assert_eq!(attempts(flags, marked(b"AQ-_")), [URL_TRY, STANDARD_TRY]);
        assert_eq!(attempts(flags, marked(b"AQ+/")), [STANDARD_TRY]);
    }
    assert_eq!(attempts(BASE64_URI, marked(b"AQgP.")), [URL_TRY, STANDARD_TRY]);
    assert_eq!(attempts(BASE64, marked(b"AQgP.")), [STANDARD_TRY]);
    assert_eq!(attempts(BASE64 | STRICT, marked(b"AQ-_")), [STANDARD_TRY]);
    assert_eq!(attempts(BASE64_URI | STRICT, marked(b"AQ+/")), [URL_TRY]);
}

/// 見出しの直前の `-` は二つまで見出しの一部で、飛ばした字にも間の字にも入らない。
#[test]
fn two_dashes_before_a_header_belong_to_it() {
    for (lead, skipped) in [("", 0), ("-", 0), ("--", 0), ("---", 1), ("x-", 1), ("x---", 2), ("-x", 2)] {
        let text = format!("{lead}-----BEGIN X-----AQgP-----END X-----");
        assert_eq!(between_headers(text.as_bytes()), Some((b"AQgP".as_slice(), skipped)), "{lead}");
    }
    for (tail, kept) in [("", 0), ("-", 0), ("--", 0), ("---", 1), ("-=", 2)] {
        let text = format!("-----BEGIN X-----AQgP{tail}-----END X-----");
        assert_eq!(between_headers(text.as_bytes()).map(|(body, _)| body.len()), Some(4usize.saturating_add(kept)), "{tail}");
    }
}

proptest! {
    /// BINARY と百分率の旗の組だけが、文字列をそのまま写す。
    #[test]
    fn only_binary_copies_the_string_as_it_is(flags in prop_oneof![any::<u32>(), Just(BINARY), Just(BINARY | PERCENT_ESCAPE)]) {
        prop_assert_eq!(copies_as_is(flags), [BINARY, BINARY | PERCENT_ESCAPE].contains(&flags));
    }

    /// W の文字列は一単位が 2 バイト。
    #[test]
    fn a_wide_unit_is_two_bytes(units in any::<usize>()) {
        prop_assert_eq!(wide_bytes(units), units.saturating_add(units));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの旗と文字列と大きさでも、書くバイトは入れ物を超えず、長さを聞くだけなら何も書かない。
    #[test]
    fn writes_fit_the_buffer(text in prop_oneof!["[-_+/=A-Za-z0-9 \t\r\n.:]{0,80}", "[0-9a-f ]{0,80}"], flags in 0u32..0x10, strict in any::<bool>(), capacity in proptest::option::of(0usize..48)) {
        let flags = if strict { flags | STRICT } else { flags };
        let made = plan(text.as_bytes(), flags, capacity);
        match capacity {
            Some(capacity) => prop_assert!(made.writes.iter().all(|write| write.len() <= capacity)),
            None => prop_assert!(made.writes.is_empty()),
        }
    }
}
