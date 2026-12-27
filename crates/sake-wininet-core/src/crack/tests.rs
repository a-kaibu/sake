//! 分解と戻し方の性質。

use proptest::prelude::*;
use sake_num::{Absent, OrAbsent as _};

use super::{Mode, Parsed, crack, file_name, in_place, lenient, strict};

/// URL らしい並び: 区切りの字と `%` を多く含む。
fn url() -> impl Strategy<Value = Vec<u8>> {
    let word = prop_oneof![
        Just("http"), Just("file"), Just("mailto"), Just("news"), Just("x"), Just("ftp"),
        Just(":"), Just("//"), Just("/"), Just("\\"), Just("@"), Just("?"), Just("#"), Just("["), Just("]"), Just("%"),
        Just("%41"), Just("%00"), Just("%2F"), Just("a"), Just("80"), Just("."), Just(" "), Just("C|"), Just("localhost"),
    ];
    proptest::collection::vec(prop_oneof![8 => word.prop_map(|w| w.as_bytes().to_vec()), 1 => proptest::collection::vec(any::<u8>(), 1..3)], 0..16)
        .prop_map(|parts| parts.concat())
}

fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![Just(Mode::Plain), Just(Mode::Decode), Just(Mode::Escape)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn pieces_stay_inside_the_url(url in url(), mode in mode(), extra in any::<bool>()) {
        let Parsed { work, parts } = crack(&url, mode, extra);
        prop_assert_eq!(work.len(), url.len());
        if let Ok(cracked) = parts {
            let pieces = [Some(cracked.scheme), cracked.host, cracked.user, cracked.pass, Some(cracked.path), cracked.extra];
            for piece in pieces.into_iter().flatten() {
                prop_assert!(piece.len <= piece.raw);
                prop_assert!(piece.at.checked_add(piece.raw).is_some_and(|end| end <= url.len()));
            }
        }
    }

    #[test]
    fn a_url_without_extra_wanted_has_none(url in url(), mode in mode()) {
        if let Ok(cracked) = crack(&url, mode, false).parts {
            prop_assert_eq!(cracked.extra, None);
        }
    }

    #[test]
    fn an_unflagged_url_without_percent_is_not_rewritten(url in url()) {
        if !url.contains(&b'%') {
            prop_assert_eq!(crack(&url, Mode::Plain, true).work, url);
        }
    }

    #[test]
    fn escapes_shrink_and_keep_other_units(text in proptest::collection::vec(any::<u8>(), 0..24)) {
        let out = lenient(&text);
        prop_assert!(out.len() <= text.len());
        if !text.contains(&b'%') {
            prop_assert_eq!(out, text);
        }
    }

    #[test]
    fn a_strict_unescape_refuses_broken_escapes_and_zeros(byte in any::<u8>(), tail in "[g-z]{0,3}") {
        let spelled = format!("%{byte:02x}{tail}");
        let want = (byte != 0).then(|| [&[byte], tail.as_bytes()].concat());
        prop_assert_eq!(strict(spelled.as_bytes()), want);
        let broken = format!("%{tail}");
        prop_assert_eq!(strict(broken.as_bytes()), None);
    }

    #[test]
    fn an_in_place_decode_keeps_the_length_and_the_tail(text in proptest::collection::vec(prop_oneof![Just(b'%'), Just(b'4'), Just(b'1'), Just(b'0'), Just(b'z')], 0..16)) {
        let buffer = in_place(&text);
        prop_assert_eq!(buffer.len(), text.len());
        let decoded = lenient(&text);
        let written = decoded.iter().position(|&c| c == 0).absent(Absent::NotFound, decoded.len());
        prop_assert_eq!(buffer.get(..written), decoded.get(..written));
        if let Some(after) = written.checked_add(1) {
            prop_assert_eq!(buffer.get(after..), text.get(after..));
        }
    }

    #[test]
    fn file_names_have_no_forward_slashes_from_the_url(source in "[a-zC:|/.?#\\\\]{0,16}") {
        let units: Vec<u16> = source.encode_utf16().collect();
        if let Some(name) = file_name(&units) {
            prop_assert!(!name.is_empty());
            prop_assert!(!name.contains(&u16::from(b'/')));
            prop_assert!(!name.contains(&u16::from(b'?')));
        }
    }
}

#[test]
fn the_flags_name_a_mode() {
    let modes = [0, 0x1000_0000, 0x8000_0000, 0x9000_0000].map(Mode::of);
    assert_eq!(modes, [Some(Mode::Plain), Some(Mode::Decode), Some(Mode::Escape), Some(Mode::Escape)]);
    for flags in [1, 0x0200_0000, 0x0400_0000, 0x2000_0000, 0x1000_0001, 0x8000_0002] {
        assert_eq!(Mode::of(flags), None);
    }
}
