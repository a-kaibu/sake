use proptest::prelude::*;

use super::*;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn chosen(from: u32, to: u32, len: u32) -> Selection {
    Selection::default().chosen(from..to, len)
}

fn changed(text: &str, caret: u32) -> Option<Edited> {
    Some(Edited::Changed { units: units(text), caret })
}

/// 明らかな数え方のモデル: 文字の列と選択を `String` で持ち、置き換える。
fn model(text: &str, from: usize, to: usize, put: &str) -> Option<Edited> {
    let mut new = text.to_owned();
    new.replace_range(from..to, put);
    changed(&new, u32::try_from(from.saturating_add(put.len())).ok()?)
}

/// ASCII の文字と、その中の選択 (始め ≦ 終わり)。
fn selected() -> impl Strategy<Value = (String, usize, usize)> {
    "[ -~]{0,12}".prop_flat_map(|text| {
        let len = text.len();
        (Just(text), 0..=len, 0..=len).prop_map(|(text, a, b)| (text, a.min(b), a.max(b)))
    })
}

fn selection_of(text: &str, from: usize, to: usize) -> Selection {
    let [from, to, len] = [from, to, text.len()].map(|at| u32::try_from(at).unwrap());
    chosen(from, to, len)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn typing_matches_a_string_model(
        (text, from, to) in selected(),
        unit in prop_oneof![Just(BACKSPACE), 0x20u16..=0x7E, any::<u16>()],
    ) {
        let want = match unit {
            BACKSPACE if from != to => model(&text, from, to, ""),
            BACKSPACE if from == 0 => Some(Edited::Same),
            BACKSPACE => model(&text, from.saturating_sub(1), to, ""),
            0x20..=0x7E => model(&text, from, to, &char::from(u8::try_from(unit).unwrap()).to_string()),
            _ => None,
        };
        prop_assert_eq!(character(&units(&text), selection_of(&text, from, to), unit), want);
    }

    #[test]
    fn delete_matches_a_string_model((text, from, to) in selected()) {
        let want = if from != to {
            None
        } else if from == text.len() {
            Some(Edited::Same)
        } else {
            model(&text, from, from.saturating_add(1), "")
        };
        prop_assert_eq!(delete(&units(&text), selection_of(&text, from, to)), want);
    }

    #[test]
    fn non_ascii_text_is_refused(mut text in prop::collection::vec(any::<u16>(), 1..8), at in any::<prop::sample::Index>(), unit in any::<u16>()) {
        let at = at.index(text.len());
        text[at] |= 0x80;
        prop_assert_eq!(character(&text, Selection::default(), unit), None);
        prop_assert_eq!(delete(&text, Selection::default()), None);
    }

    /// 文字の幅の列を作り、全ての境目の中で `offset` に最も近い (同じ近さなら後ろの) ものと比べる。
    #[test]
    fn a_click_takes_the_nearest_boundary_of_any_widths(widths in prop::collection::vec(1i64..20, 0..10), offset in -5i64..120) {
        let mut boundaries = vec![0i64];
        for width in &widths {
            boundaries.push(boundaries[boundaries.len().saturating_sub(1)].saturating_add(*width));
        }
        let want = (0..boundaries.len()).min_by_key(|&at| (boundaries[at].abs_diff(offset), usize::MAX.saturating_sub(at))).unwrap();
        prop_assert_eq!(position(offset, &boundaries[1..]), u32::try_from(want).unwrap());
    }

    #[test]
    fn a_motion_moves_an_empty_selection_by_one_step(len in any::<u32>(), at in any::<u32>()) {
        let at = at.min(len);
        for (key, want) in [(Motion::Home, 0), (Motion::End, len), (Motion::Left, at.saturating_sub(1)), (Motion::Right, at.saturating_add(1).min(len))] {
            prop_assert_eq!(motion(len, chosen(at, at, len), key), Some(want));
        }
    }
}

#[test]
fn typed_characters_replace_the_selection() {
    let text = units("cab");
    assert_eq!(character(&text, chosen(1, 1, 3), u16::from(b'X')), changed("cXab", 2));
    assert_eq!(character(&text, chosen(0, 3, 3), u16::from(b'z')), changed("z", 1));
    assert_eq!(character(&text, chosen(0, 1, 3), BACKSPACE), changed("ab", 0));
    assert_eq!(character(&text, chosen(2, 2, 3), BACKSPACE), changed("cb", 1));
    assert_eq!(character(&text, chosen(0, 0, 3), BACKSPACE), Some(Edited::Same));
    assert_eq!(character(&text, chosen(0, 0, 3), 0x0D), None);
    assert_eq!(character(&text, chosen(0, 0, 3), 0x3042), None);
    assert_eq!(character(&[0x3042], chosen(0, 0, 1), u16::from(b'a')), None);
}

#[test]
fn delete_removes_the_next_character() {
    let text = units("hello");
    assert_eq!(delete(&text, chosen(4, 4, 5)), changed("hell", 4));
    assert_eq!(delete(&text, chosen(5, 5, 5)), Some(Edited::Same));
    assert_eq!(delete(&text, chosen(1, 3, 5)), None);
}

/// guest/editline.golden の click と press: 幅 6 の 4 文字で、余白 1。
#[test]
fn a_click_takes_the_nearest_boundary() {
    let ends = [6, 12, 18, 24];
    for (x, caret) in [(1, 0), (3, 0), (4, 1), (5, 1), (6, 1), (10, 2), (20, 3), (100, 4)] {
        assert_eq!(position(x - 1, &ends), caret, "x={x}");
    }
    assert_eq!(position(-5, &ends), 0);
    assert_eq!(position(9, &[]), 0);
}

#[test]
fn motions_stay_inside_the_text() {
    for at in 0..=5 {
        for key in [Motion::Home, Motion::End, Motion::Left, Motion::Right] {
            assert!(motion(5, chosen(at, at, 5), key).is_some_and(|to| to <= 5));
        }
    }
    assert_eq!(motion(5, chosen(2, 2, 5), Motion::Right), Some(3));
    assert_eq!(motion(5, chosen(1, 3, 5), Motion::Home), None);
}
