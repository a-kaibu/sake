//! 区切りの試験。

use proptest::prelude::*;

use super::{CONTEXTUAL, CONTROL, Mode, divided, mode_of};
use crate::kinds::{Way, breaks, kind_of};

/// `text` の部分の始まりと種類の並び。
fn parts(text: &str, mode: Mode) -> Option<Vec<(usize, u8)>> {
    let units: Vec<u16> = text.encode_utf16().collect();
    Some(divided(&units, mode)?.into_iter().map(|item| (item.at, item.script)).collect())
}

/// 空白は前の部分に続き、先頭では次の部分に入り、制御文字の後では自分の部分を作る。
#[test]
fn spaces_join_the_part_before_them() {
    for (text, expected) in [
        ("A 1", vec![(0, 5), (2, 4)]),
        ("  A", vec![(0, 5)]),
        ("\n A", vec![(0, 0x17), (1, 1), (2, 5)]),
        (" \n\n", vec![(0, 1), (1, 0x17), (2, 0x17)]),
        ("\0\0\n", vec![(0, 0x17), (2, 0x17)]),
        ("A \u{3000}\u{3000}", vec![(0, 5)]),
        ("A\u{3000}", vec![(0, 5), (1, 0x16)]),
        ("A \u{A0}A", vec![(0, 5)]),
        ("A \u{A0}\u{A0}A", vec![(0, 5), (2, 3), (4, 5)]),
        ("\u{A0}\u{3000}A", vec![(0, 3), (2, 5)]),
        ("\u{A0}\u{A0}\u{3000}", vec![(0, 3), (2, 0x16)]),
    ] {
        assert_eq!(parts(text, Mode::Plain), Some(expected), "{text:?}");
    }
    assert_eq!(parts("\u{E9A}", Mode::Plain), None);
}

/// 数字の並びは前の空白も後ろの空白も含まない部分になり、前の文字に従えば種類が替わる。
#[test]
fn digits_make_their_own_parts() {
    let plain = Mode::Directed { contextual: false };
    let contextual = Mode::Directed { contextual: true };
    assert_eq!(parts("A 1 B", plain), Some(vec![(0, 5), (2, 4), (3, 5)]));
    assert_eq!(parts("A1.2", contextual), Some(vec![(0, 5), (1, 6)]));
    assert_eq!(parts("%\u{FF11}3", plain), Some(vec![(0, 4), (1, 6), (2, 4)]));
    assert_eq!(parts("\n A", plain), Some(vec![(0, 0x17), (1, 5)]));
}

/// 測った文字の中の、区切り方を分ける文字。
fn unit() -> impl Strategy<Value = u16> {
    let edges: [u16; 16] = [0, 1, 9, 10, 13, 0x20, 0x24, 0x2B, 0x2C, 0x31, 0x41, 0xA0, 0x3000, 0x3042, 0x4E00, 0xFF11];
    prop_oneof![4 => proptest::sample::select(edges.to_vec()), 1 => 0u16..0x100, 1 => any::<u16>()]
}

/// 三つの区切り方。
fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![Just(Mode::Plain), Just(Mode::Directed { contextual: false }), Just(Mode::Directed { contextual: true })]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 測っていない文字の有る並びだけを断り、部分は並びの始まりから後ろへ隙間なく続く。数字の印は数字の並びの部分だけに付く。
    #[test]
    fn parts_cover_the_text(units in proptest::collection::vec(unit(), 0..24), mode in mode()) {
        let unknown = units.iter().any(|unit| kind_of(*unit).is_none());
        let found = divided(&units, mode);
        prop_assert_eq!(found.is_none(), unknown);
        let Some(items) = found else { return Ok(()) };
        prop_assert_eq!(items.first().map(|item| item.at), (!units.is_empty()).then_some(0));
        prop_assert!(items.iter().zip(items.iter().skip(1)).all(|(one, next)| one.at < next.at));
        prop_assert!(items.iter().all(|item| item.at < units.len()));
        for (number, item) in items.iter().enumerate() {
            let end = items.get(number.strict_add(1)).map_or(units.len(), |next| next.at);
            let letters = units[item.at..end].iter().any(|unit| kind_of(*unit).is_some_and(|kind| kind.way == Way::Letter));
            let numbers = units.iter().any(|unit| kind_of(*unit).is_some_and(|kind| kind.way == Way::Digit));
            prop_assert!(item.level == 0 || mode != Mode::Plain && numbers && !letters);
            let control = units[item.at..end].iter().filter(|unit| kind_of(**unit).is_some_and(|kind| kind.script == CONTROL)).count();
            prop_assert!(control == 0 || control == end.strict_sub(item.at) && item.script == CONTROL);
        }
    }

    /// 改行の答えは文字ごとに一つで、後ろに何を足しても前の文字の答えは変わらない。
    #[test]
    fn breaks_look_only_backwards(units in proptest::collection::vec(unit(), 0..16), more in proptest::collection::vec(unit(), 0..8)) {
        let joined: Vec<u16> = units.iter().chain(&more).copied().collect();
        let whole = breaks(&joined);
        prop_assert_eq!(whole.is_none(), joined.iter().any(|unit| kind_of(*unit).is_none()));
        if let (Some(whole), Some(front)) = (whole, breaks(&units)) {
            prop_assert_eq!(whole.len(), joined.len());
            prop_assert_eq!(&whole[..units.len()], front.as_slice());
        }
        // 二文字目からの答えは、直前の文字との二文字だけを渡したときと同じ。
        if let Some(whole) = breaks(&joined) {
            for (pair, answer) in joined.windows(2).zip(whole.iter().skip(1)) {
                prop_assert_eq!(breaks(pair).and_then(|two| two.get(1).copied()), Some(*answer));
            }
        }
    }

    /// 向きを決める印も制御文字も無ければ素の区切り方で、前の文字に従うのは印と旗の両方があるときだけ。
    #[test]
    fn a_state_or_a_control_directs_the_text(units in proptest::collection::vec(unit(), 0..4), flag: bool, noise: u32, state in prop_oneof![Just(0u16), any::<u16>()]) {
        let control = noise & !CONTEXTUAL | if flag { CONTEXTUAL } else { 0 };
        let controls = units.iter().filter_map(|unit| kind_of(*unit)).filter(|kind| kind.script == CONTROL).count();
        let expected = match (state, controls) {
            (0, 0) => Mode::Plain,
            (0, _) => Mode::Directed { contextual: false },
            _ => Mode::Directed { contextual: flag },
        };
        prop_assert_eq!(mode_of(&units, control, state), expected);
    }
}
