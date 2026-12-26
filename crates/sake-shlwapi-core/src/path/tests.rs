//! パスの規則の性質。どの働きも任意の列で範囲を守ることと、探す・引用するといった働きを素直な数え方と比べる。

use super::{
    Answer, Buffer, Form, Op, Walk, add_backslash, add_extension, apply, canonicalize, combine, drive_number, find_extension, find_file_name, find_next_component, get_args, is_file_spec, is_relative, is_root, is_unc, is_unc_server,
    is_unc_server_share, quote_spaces, remove_args, remove_backslash, remove_blanks, remove_extension, remove_file_spec, rename_extension, skip_root, strip_path, strip_to_root, unquote_spaces,
};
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

/// 根の形。
#[derive(Clone, Debug)]
enum Root {
    /// 根の無い道筋。
    Bare,
    /// 今のドライブの根。
    Slash,
    /// ドライブの根 `C:\`。
    Drive(char),
    /// `\\server\share`。
    Share(String, String),
}

impl Root {
    /// 根の字。部分が続くときは、間の `\` まで。
    fn text(&self, followed: bool) -> String {
        match self {
            Root::Bare => String::new(),
            Root::Slash => "\\".to_owned(),
            Root::Drive(letter) => format!("{letter}:\\"),
            Root::Share(server, share) => format!("\\\\{server}\\{share}{}", if followed { "\\" } else { "" }),
        }
    }

    /// W の接頭辞を付けた根の字 (付けられる形だけ)。
    fn prefixed(&self, followed: bool) -> Option<String> {
        match self {
            Root::Bare | Root::Slash => None,
            Root::Drive(_) => Some(format!("\\\\?\\{}", self.text(followed))),
            Root::Share(..) => Some(format!("\\\\?\\UNC{}", self.text(followed).strip_prefix('\\')?)),
        }
    }
}

/// 部分の名前。
fn word() -> impl Strategy<Value = String> {
    "[abcXYZ019_-]{1,5}"
}

/// 根と、その後ろの名前の並び。
fn built() -> impl Strategy<Value = (Root, Vec<String>)> {
    let root = prop_oneof![Just(Root::Bare), Just(Root::Slash), prop::char::ranges(vec!['a'..='z', 'A'..='Z'].into()).prop_map(Root::Drive), (word(), word()).prop_map(|(server, share)| Root::Share(server, share))];
    (root, prop::collection::vec(word(), 0..4))
}

/// 単位の列。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `text` に `change` を施した後の、終わりの 0 の前まで。
fn changed(text: &str, change: impl FnOnce(&[u16], &mut Buffer)) -> String {
    let text = wide(text);
    let mut buffer = Buffer::new(&text);
    change(&text, &mut buffer);
    held(&buffer).into_iter().filter_map(|unit| char::from_u32(unit.into())).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 組み立てた道筋の根は、組み立てた通りに見分け、切り、飛ばす。W の接頭辞の付いた形も同じ。
    #[test]
    fn the_root_of_a_built_path(form in form(), (root, names) in built(), prefix: bool) {
        let followed = !names.is_empty();
        let (head, whole) = match root.prefixed(followed).filter(|_| prefix && matches!(form, Form::Wide)) {
            Some(head) => (head, root.prefixed(false).unwrap_or_default()),
            None => (root.text(followed), root.text(false)),
        };
        let path = format!("{head}{}", names.join("\\"));
        let units = wide(&path);
        let bare = matches!(root, Root::Bare);
        prop_assert_eq!(is_relative(&units), bare);
        prop_assert_eq!(is_root(form, &units), !bare && !followed);
        prop_assert_eq!(is_unc(form, &units), matches!(root, Root::Share(..)));
        prop_assert_eq!(is_unc_server_share(form, &units), matches!(root, Root::Share(..)) && !followed);
        prop_assert!(!is_unc_server(form, &units));
        prop_assert_eq!(is_file_spec(form, &units), bare && names.len() < 2);
        prop_assert_eq!(skip_root(form, &units), (!bare).then_some(head.len()));
        let number = if let Root::Drive(letter) = root { "abcdefghijklmnopqrstuvwxyz".find(letter.to_ascii_lowercase()).and_then(|at| i32::try_from(at).ok()).unwrap_or(-1) } else { -1 };
        prop_assert_eq!(drive_number(form, &units), number);
        let mut cut = false;
        let left = changed(&path, |s, buffer| cut = strip_to_root(form, s, buffer));
        prop_assert_eq!((cut, left), (!bare, whole));
        if let Root::Share(server, _) = &root {
            let alone = wide(&format!("\\\\{server}"));
            prop_assert!(is_unc_server(form, &alone));
        }
    }

    /// 名前を一つずつ、前からも後ろからも取り出せる。
    #[test]
    fn the_names_of_a_built_path(form in form(), (root, mut names) in built()) {
        let mut rest = names.join("\\");
        for name in &names {
            let units = wide(&rest);
            let next = find_next_component(form, &units);
            prop_assert_eq!(next, Some(units.len().min(name.len().saturating_add(1))));
            rest = rest.chars().skip(next.unwrap_or(0)).collect();
        }
        prop_assert_eq!(find_next_component(form, &wide(&rest)), None);
        while let Some(last) = names.pop() {
            let path = format!("{}{}", root.text(true), [names.as_slice(), std::slice::from_ref(&last)].concat().join("\\"));
            prop_assert_eq!(changed(&path, |s, buffer| strip_path(form, s, buffer)), last.clone());
            let mut removed = false;
            let left = changed(&path, |s, buffer| removed = remove_file_spec(form, s, buffer));
            let parent = format!("{}{}", root.text(!names.is_empty()), names.join("\\"));
            prop_assert_eq!((removed, left), (true, parent), "{}", path);
            // 終わりの `\` は一つだけ外れ、根のものは残る。
            let slashed = format!("{path}\\");
            prop_assert_eq!(changed(&slashed, |s, buffer| { let _last = remove_backslash(form, s, buffer); }), path);
        }
        if matches!(root, Root::Slash | Root::Drive(_)) {
            prop_assert_eq!(changed(&root.text(false), |s, buffer| { let _last = remove_backslash(form, s, buffer); }), root.text(false));
        }
    }

    /// `.` は消え、`..` は前の名前を消し、根より前へは戻らない。
    #[test]
    fn dots_fold_like_a_stack(form in form(), letter in prop::char::range('A', 'Z'), parts in prop::collection::vec(prop_oneof![Just(".".to_owned()), Just("..".to_owned()), word()], 0..8)) {
        let mut stack: Vec<&str> = Vec::new();
        for part in &parts {
            match part.as_str() {
                "." => {}
                ".." => {
                    stack.pop();
                }
                name => stack.push(name),
            }
        }
        let text = format!("{letter}:\\{}", parts.join("\\"));
        let mut done = false;
        let folded = changed(&text, |s, buffer| {
            *buffer = Buffer::blank();
            done = canonicalize(form, s, buffer);
        });
        // 終わりが `..` か `.` でなければ、`\` は間にだけある。
        prop_assert_eq!((done, folded), (true, format!("{letter}:\\{}", stack.join("\\"))), "{}", text);
    }

    /// 拡張子は、無い名前にだけ足され、いつでも替えられる。260 に収まらなければ何もしない。
    #[test]
    fn extensions_are_added_and_replaced(form in form(), stem in prop_oneof![word(), "[a-z]{245,258}"], old in prop::option::of(word()), new in word()) {
        let path = old.as_ref().map_or(stem.clone(), |old| format!("{stem}.{old}"));
        let new = format!(".{new}");
        let units = wide(&new);
        let (mut added, mut renamed) = (false, false);
        let after = changed(&path, |s, buffer| added = add_extension(form, s, &units, buffer));
        let fits = stem.len().saturating_add(new.len()) < 260;
        prop_assert_eq!(added, fits && old.is_none());
        prop_assert_eq!(after, if added { format!("{stem}{new}") } else { path.clone() });
        let after = changed(&path, |s, buffer| renamed = rename_extension(form, s, &units, buffer));
        prop_assert_eq!((renamed, after), if fits { (true, format!("{stem}{new}")) } else { (false, path) });
    }

    /// 引数は、引用符の外の初めの空白から後ろ。前後の空白だけが削れる。
    #[test]
    fn arguments_and_blanks_are_cut(form in form(), command in word(), inner in prop::option::of("[a-z ]{0,8}"), arguments in "[a-z]{0,4}[a-z ]{0,6}", spaces in 1..4usize, before in 0..4usize) {
        let command = inner.map_or(command.clone(), |inner| format!("\"{inner}\"{command}"));
        let path = format!("{command}{}{arguments}", " ".repeat(spaces));
        prop_assert_eq!(changed(&path, |s, buffer| remove_args(form, s, buffer)), command.clone());
        prop_assert_eq!(changed(&command, |s, buffer| remove_args(form, s, buffer)), command);
        let blank = format!("{}{path}", " ".repeat(before));
        prop_assert_eq!(changed(&blank, remove_blanks), blank.trim_matches(' '));
    }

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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// 名前は空でない最後の部分。その部分に `:` が一つだけあって、後に字が続くなら、`:` の後から。
    #[test]
    fn the_name_is_the_last_filled_part(text in r"[ab:\\/. ]{0,10}") {
        let mut expected = 0usize;
        let mut start = 0usize;
        for part in text.split(['\\', '/']) {
            if !part.is_empty() {
                expected = match part.split_once(':') {
                    Some((drive, rest)) if !rest.is_empty() && !rest.contains(':') => start.saturating_add(drive.len()).saturating_add(1),
                    _ => start,
                };
            }
            start = start.saturating_add(part.len()).saturating_add(1);
        }
        prop_assert_eq!(find_file_name(Form::Wide, &wide(&text)), expected);
        let extension = text.rsplit(['\\', ' ']).next().and_then(|last| last.rfind('.').map(|dot| text.len().saturating_sub(last.len()).saturating_add(dot)));
        prop_assert_eq!(find_extension(Form::Wide, &wide(&text)), extension.unwrap_or(text.len()));
    }
}
