//! パスの規則の性質。どの働きも任意の列で範囲を守ることと、探す・引用するといった働きを素直な数え方と比べる。

use super::{Answer, Buffer, Form, Op, Walk, add_backslash, apply, combine, find_extension, find_file_name, get_args, quote_spaces, remove_extension, unquote_spaces};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

/// 932 の先頭のバイト。
fn lead(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9F | 0xE0..=0xFC)
}

/// 三つの形。
fn form() -> impl Strategy<Value = Form> {
    prop_oneof![Just(Form::Wide), Just(Form::Ansi(Walk::Single)), Just(Form::Ansi(Walk::Paired(lead)))]
}

/// 根や接頭辞の出やすい、終わりの 0 でない単位の列。
fn text() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![prop::sample::select("\\/:.?\" *{}-CUNaz09".encode_utf16().collect::<Vec<u16>>()), 1u16..0x100];
    let head = prop::sample::select(vec!["", "\\\\", "C:", "C:\\", "\\\\?\\", "\\\\?\\UNC\\", "\\\\?\\Volume{", "\""]);
    let body = prop_oneof![prop::collection::vec(unit.clone(), 0..24), prop::collection::vec(unit, 250..270)];
    (head, body).prop_map(|(head, body)| head.encode_utf16().chain(body).collect())
}

/// 区切りも空白も `.` も持たない名前。
fn name() -> impl Strategy<Value = Vec<u16>> {
    prop::collection::vec(prop::sample::select("abcXYZ019_-".encode_utf16().collect::<Vec<u16>>()), 1..6)
}

/// 終わりの 0 の前まで。
fn held(buffer: &Buffer) -> Vec<u16> {
    buffer.units().iter().copied().take_while(|&unit| unit != 0).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn every_operation_takes_any_text(form in form(), text in text(), ext in prop::collection::vec(1u16..0x100, 0..6), more in text()) {
        for op in Op::ALL {
            let mut buffer = Buffer::new(&text);
            let answer = apply(form, op, &text, &ext, &mut buffer);
            if let Answer::Place(Some(place)) = answer {
                prop_assert!(place <= buffer.units().len());
            }
            prop_assert!(buffer.units().contains(&0));
        }
        let mut out = Buffer::new(&[]);
        if combine(form, &text, &more, &mut out) {
            prop_assert!(held(&out).len() < 260);
        }
        prop_assert!(find_file_name(form, &text) <= text.len());
        prop_assert!(find_extension(form, &text) <= text.len());
        prop_assert!(get_args(form, &text) <= text.len());
    }

    #[test]
    fn the_extension_of_a_built_name(form in form(), folders in prop::collection::vec(name(), 0..3), stem in name(), extensions in prop::collection::vec(name(), 0..3)) {
        let mut path: Vec<u16> = Vec::new();
        for folder in folders {
            path.extend(folder);
            path.push(u16::from(b'\\'));
        }
        let start = path.len();
        path.extend(stem);
        let mut last = None;
        for extension in extensions {
            last = Some(path.len());
            path.push(u16::from(b'.'));
            path.extend(extension);
        }
        prop_assert_eq!(find_file_name(form, &path), start);
        prop_assert_eq!(find_extension(form, &path), last.unwrap_or(path.len()));
        let mut buffer = Buffer::new(&path);
        remove_extension(form, &path, &mut buffer);
        let expected: Vec<u16> = path.iter().copied().take(last.unwrap_or(path.len())).collect();
        prop_assert_eq!(held(&buffer), expected);
    }

    #[test]
    fn a_backslash_is_added_once(form in prop_oneof![Just(Form::Wide), Just(Form::Ansi(Walk::Single))], text in text()) {
        let mut buffer = Buffer::new(&text);
        let end = add_backslash(form, &text, &mut buffer);
        prop_assert_eq!(end.is_some(), text.len().saturating_add(1) < 260);
        if let Some(end) = end {
            let after = held(&buffer);
            prop_assert_eq!(end, after.len());
            prop_assert!(after.is_empty() || after.last() == Some(&u16::from(b'\\')));
            let mut again = Buffer::new(&after);
            if after.len().saturating_add(1) < 260 {
                prop_assert_eq!(add_backslash(form, &after, &mut again), Some(after.len()));
                prop_assert_eq!(held(&again), after);
            }
        }
    }

    #[test]
    fn quoting_round_trips(form in form(), left in name(), right in name(), tail in prop::collection::vec(any::<bool>(), 0..250)) {
        let mut text: Vec<u16> = left.into_iter().chain([u16::from(b' ')]).chain(right).collect();
        text.extend(tail.iter().map(|&space| if space { u16::from(b' ') } else { u16::from(b'a') }));
        let mut quoted = Buffer::new(&text);
        prop_assert_eq!(quote_spaces(form, &text, &mut quoted), text.len().saturating_add(3) < 260);
        if text.len().saturating_add(3) < 260 {
            let inside = held(&quoted);
            let mut bare = Buffer::new(&inside);
            prop_assert!(unquote_spaces(&inside, &mut bare));
            prop_assert_eq!(held(&bare), text);
        }
    }
}

#[test]
fn quoting_needs_room_for_two_quotes_and_the_end() {
    for (len, fits) in [(256, true), (257, false), (258, false)] {
        let mut text = vec![u16::from(b'a'); len];
        if let Some(head) = text.first_mut() {
            *head = u16::from(b' ');
        }
        let mut buffer = Buffer::new(&text);
        assert_eq!(quote_spaces(Form::Wide, &text, &mut buffer), fits, "{len}");
    }
}
