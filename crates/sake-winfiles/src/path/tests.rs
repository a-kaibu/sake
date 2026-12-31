//! Win32 のファイル名の解釈: 受け付けた名前は C: の根からの素直な部分の並びになり、`.` と `..` を手で畳んだ模型と
//! 同じになる。区切りか `C:\` で始まる名前は根から、他 (`C:名前` を含む) は現在のディレクトリから読む。使えない文字は
//! ゲストへ INVALID_NAME を返し、空の名前は PATH_NOT_FOUND を返す。

use proptest::prelude::*;
use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::error::WinError;
use sake_kernel32_core::files::names::NamePage;
use sake_text::Wtf8;

use super::{Ending, MAX_PATH_CHARS, PathError, ascii_eq, decode, ending_of, forbidden, is_device, matches, resolve, resolve_ending, resolve_units, within_max_path};

/// 道筋の部分の文字列 (試験の名前は対になっていないサロゲートを含まない)。
fn strings(path: &HostPath) -> Vec<String> {
    path.parts().iter().map(|part| part.as_str().unwrap().to_owned()).collect()
}

/// 文字列の部分の道筋。
fn path_of(parts: &[String]) -> HostPath {
    HostPath::new(parts.iter().map(|part| Wtf8::from(part.as_str())).collect())
}

/// 根 (`C:\`)。
fn root() -> HostPath {
    HostPath::new(Vec::new())
}

/// 名前の始まりの形。
#[derive(Clone, Copy, Debug)]
enum Start {
    /// 現在のディレクトリからの相対名。
    Relative,
    /// `\` で始まる、根からの名前。
    Rooted,
    /// `C:\` で始まる絶対名。
    Absolute,
    /// `C:` に続く、現在のディレクトリからの名前。
    Drive,
}

fn start() -> impl Strategy<Value = Start> {
    prop_oneof![Just(Start::Relative), Just(Start::Rooted), Just(Start::Absolute), Just(Start::Drive)]
}

/// 名前に使える部分 (デバイスの名前にも、点や空白で終わる名前にもならない)。
fn plain_part() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{0,6}(\\.[a-z0-9]{1,3})?".prop_filter("デバイスの名前", |part| {
        let stem = part.split('.').next().unwrap_or(part);
        !["con", "prn", "aux", "nul"].contains(&stem) && !(stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")))
    })
}

/// 名前の一つの部分: 素直な名前、`.`、`..`、空 (区切りの重なり)。
#[derive(Clone, Debug)]
enum Piece {
    Plain(String),
    Here,
    Up,
    Empty,
}

fn piece() -> impl Strategy<Value = Piece> {
    prop_oneof![
        4 => plain_part().prop_map(Piece::Plain),
        1 => Just(Piece::Here),
        1 => Just(Piece::Up),
        1 => Just(Piece::Empty),
    ]
}

proptest! {
    /// 素直な部分の名前は、`\\?\` を付けても同じ道筋になる。正規化で変わる部分があれば断る。
    #[test]
    fn a_verbatim_name_is_the_plain_name(parts in prop::collection::vec(plain_part(), 0..4), trailing in any::<bool>(), odd in prop_oneof![Just("."), Just(".."), Just("a."), Just("a "), Just("nul"), Just("a/b"), Just("")]) {
        let tail = if trailing && !parts.is_empty() { "\\" } else { "" };
        let plain = format!("C:\\{}{tail}", parts.join("\\"));
        let wide = |name: &str| name.encode_utf16().collect::<Vec<u16>>();
        prop_assert_eq!(resolve_units(&wide(&format!("\\\\?\\{plain}")), &root()), Ok(path_of(&parts)));
        let changed = format!("\\\\?\\C:\\x\\{odd}\\y");
        prop_assert_eq!(resolve_units(&wide(&changed), &root()), Err(PathError::Unsupported(Kernel32Case::UncOrDeviceNamespace)));
    }

    #[test]
    fn names_fold_dots_like_the_model(pieces in prop::collection::vec(piece(), 1..8), slashes in prop::collection::vec(any::<bool>(), 8), start in start(), current in prop::collection::vec(plain_part(), 0..3)) {
        let (mut text, mut model) = match start {
            Start::Relative => (String::new(), current.clone()),
            Start::Rooted => (String::from("\\"), Vec::new()),
            Start::Absolute => (String::from("C:\\"), Vec::new()),
            Start::Drive => (String::from("C:"), current.clone()),
        };
        for (index, piece) in pieces.iter().enumerate() {
            if index > 0 {
                text.push(if slashes.get(index).copied().unwrap_or(false) { '/' } else { '\\' });
            }
            match piece {
                Piece::Plain(part) => {
                    text.push_str(part);
                    model.push(part.clone());
                }
                Piece::Here => text.push('.'),
                Piece::Up => {
                    text.push_str("..");
                    model.pop();
                }
                Piece::Empty => {}
            }
        }
        // 先頭の区切りが二つ重なると UNC になるので、その形は別に確かめる。
        prop_assume!(!(text.starts_with(['\\', '/']) && text.chars().nth(1).is_some_and(|c| c == '\\' || c == '/')));
        prop_assume!(!text.is_empty());
        // 相対名の始まりが区切りになると根からの名前になるので、その形は Rooted が確かめる。
        let prefix = match start {
            Start::Relative => 0,
            Start::Drive => 2,
            Start::Rooted | Start::Absolute => text.len(),
        };
        prop_assume!(!text.get(prefix..).unwrap_or_default().starts_with(['\\', '/']));
        let resolved = resolve(text.as_bytes(), NamePage::ansi(CodePage::Western), &path_of(&current));
        prop_assert_eq!(resolved.as_ref().map(strings), Ok(model), "{}", text);
    }

    #[test]
    fn any_name_is_plain_parts_or_refused(name in prop::collection::vec(any::<u8>(), 0..40)) {
        match resolve(&name, NamePage::ansi(CodePage::Western), &root()) {
            Ok(path) => {
                for part in strings(&path) {
                    let part = part.as_str();
                    prop_assert!(!part.is_empty() && part != "." && part != "..");
                    prop_assert!(!part.contains(['\\', '/', ':']));
                    prop_assert!(!part.bytes().any(|byte| byte < 0x20 || b"<>\"|?*".contains(&byte)));
                    prop_assert!(!part.ends_with(['.', ' ']));
                }
            }
            Err(PathError::Guest(error)) => {
                prop_assert!(error == WinError::INVALID_NAME || (error == WinError::PATH_NOT_FOUND && name.is_empty()));
            }
            Err(PathError::Unsupported(_)) => {}
        }
    }
}

#[test]
fn refused_forms_are_refused() {
    assert_eq!(resolve(b"", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Err(PathError::Guest(WinError::PATH_NOT_FOUND)));
    assert_eq!(resolve(b"a<b", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Err(PathError::Guest(WinError::INVALID_NAME)));
    for name in [&b"\\\\server\\share"[..], b"D:\\a", b"a:b", b"a.\\b", b"a \\b", b"...", b"CON", b"com1.txt"] {
        assert!(matches!(resolve(name, NamePage::ansi(CodePage::Western), &root()), Err(PathError::Unsupported(_))), "{name:?}");
    }
    // 終わりの部分の点と空白は、名前に入らない (guest/fullname.golden)。
    for name in [&b"a."[..], b"a ", b"a. ."] {
        assert_eq!(resolve(name, NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Ok(vec!["a".to_owned()]));
    }
    // 1252 の ASCII でないバイトは表の文字の名前 (0x81 は文字の無いバイトで U+0081)。
    assert_eq!(resolve(b"\xE3\x81\x82", NamePage::ansi(CodePage::Western), &root()).map(|path| strings(&path)), Ok(vec!["ã\u{81}‚".to_owned()]));
}

/// 最初のコロン、途中のコロン、コロンに似た非 ASCII 文字を区別する。
#[test]
fn a_leading_colon_is_not_a_stream_name() {
    for name in [&[0x00e9][..], &[0x083a], &[0xff1a], &[0xd800], &[0xdc00], &[0xd83d, 0xde00]] {
        let ordinary = HostPath::new(vec![Wtf8::from_units(name)]);
        assert_eq!(resolve_units(name, &root()), Ok(ordinary));
        let mut leading = vec![u16::from(b':')];
        leading.extend_from_slice(name);
        assert_eq!(resolve_units(&leading, &root()), Err(PathError::Guest(WinError::INVALID_NAME)));
        let mut stream = name.to_vec();
        stream.extend([u16::from(b':'), u16::from(b'x')]);
        assert_eq!(resolve_units(&stream, &root()), Err(PathError::Unsupported(Kernel32Case::ColonInName)));
        stream.extend([u16::from(b'\\'), u16::from(b'x')]);
        assert_eq!(resolve_units(&stream, &root()), Err(PathError::Guest(WinError::INVALID_NAME)));
    }
}

proptest! {
    #[test]
    fn the_first_wtf8_byte_detects_an_ascii_colon(units in prop::collection::vec(any::<u16>(), 0..40)) {
        let name = Wtf8::from_units(&units);
        prop_assert_eq!(name.as_bytes().first() == Some(&b':'), units.first() == Some(&u16::from(b':')));
    }
}

/// guest/findfile.golden の型紙と名前 (Windows 実機の答え)。
const MEASURED: [(&str, &[&str]); 5] = [
    ("*", &[".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]),
    ("*.txt", &["Alpha.txt", "beta.TXT"]),
    ("?????.txt", &["Alpha.txt", "beta.TXT"]),
    ("*.*", &[".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"]),
    ("*.zzz", &[]),
];

#[test]
fn dos_wildcards_match_like_windows() {
    let names = [".", "..", "Alpha.txt", "beta.TXT", "gamma.dat", "LongFileName.text", "sub"];
    for (pattern, expected) in MEASURED {
        let found: Vec<&str> = names.iter().copied().filter(|name| matches(&Wtf8::from(pattern), &Wtf8::from(*name))).collect();
        assert_eq!(found, expected, "{pattern}");
    }
    assert!(matches(&Wtf8::from("ALPHA.TXT"), &Wtf8::from("Alpha.txt")));
    assert!(!matches(&Wtf8::from("Alpha.txt"), &Wtf8::from("Alpha.txt2")));
    // 対になっていないサロゲートは一つの符号点として `?` に合い、大文字の表で写されない (guest/lonename.golden)。
    let lone = Wtf8::from_units(&[0x61, 0xD800, 0x62]);
    assert!(matches(&Wtf8::from("a?b"), &lone));
    assert!(matches(&Wtf8::from("A*"), &lone));
    assert!(!matches(&Wtf8::from_units(&[0x61, 0xDC00, 0x62]), &lone));
}

/// 長さは `.` と `..` を畳む前に、現在のディレクトリとつないで数える (guest/attrlong.golden)。
#[test]
fn names_over_max_path_are_counted_before_folding() {
    let windows = HostPath::new(vec![Wtf8::from("Windows")]);
    let long = |head: &str, count: usize| resolve(format!("{head}{}", "a".repeat(count)).as_bytes(), NamePage::ansi(CodePage::Western), &windows).map(|path| strings(&path).len());
    let over = Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath));
    let invalid = Err(PathError::Guest(WinError::INVALID_NAME));
    let rows = [("", 248, Ok(2)), ("", 249, over), ("C:", 248, Ok(2)), ("C:", 249, over), ("..\\", 245, Ok(1)), ("..\\", 246, over), ("C:\\", 255, Ok(1)), ("C:\\", 256, invalid), ("\\", 257, over)];
    for (head, count, want) in rows {
        assert_eq!(long(head, count), want, "{head} {count}");
    }
}

proptest! {
    #[test]
    fn a_plain_name_matches_itself_in_any_case(name in plain_part(), flips in prop::collection::vec(any::<bool>(), 12)) {
        let changed: String = name.chars().zip(flips.iter().cycle()).map(|(c, flip)| if *flip { c.to_ascii_uppercase() } else { c }).collect();
        prop_assert!(matches(&Wtf8::from(name.as_str()), &Wtf8::from(changed.as_str())));
        prop_assert!(matches(&Wtf8::from("*"), &Wtf8::from(changed.as_str())));
    }

    /// ASCII の比べ方は大文字と小文字を区別せず、デバイスの名前は拡張子と後ろの空白によらない。
    #[test]
    fn a_device_name_ignores_case_and_the_extension(at in 0usize..6, port in 1u8..=9, extension in "( *\\.[a-z]{0,3})?", flips in prop::collection::vec(any::<bool>(), 8), plain in plain_part()) {
        let numbered = [format!("com{port}"), format!("lpt{port}")];
        let name = ["con", "prn", "aux", "nul", numbered[0].as_str(), numbered[1].as_str()][at];
        let changed: String = name.chars().zip(&flips).map(|(c, flip)| if *flip { c.to_ascii_uppercase() } else { c }).collect();
        let units = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
        prop_assert!(ascii_eq(&units(&changed), name.as_bytes()));
        let (longer, extended) = (format!("{changed}x"), format!("{changed}{extension}"));
        prop_assert!(!ascii_eq(&units(&longer), name.as_bytes()));
        prop_assert!(is_device(&units(&extended)));
        prop_assert!(!is_device(&units(&plain)));
    }

    /// 終わり方は最後の単位だけで決まり、文字にした名前と長さの上限の見方は、畳む前の単位の数だけで決まる。
    #[test]
    fn endings_and_lengths_are_read_from_the_units(name in "[a-m/\\\\]{1,12}", long in 0usize..300, current in prop::collection::vec("[a-m]{1,9}", 0..4)) {
        let here = path_of(&current);
        let page = NamePage::ansi(CodePage::Western);
        let units: Vec<u16> = name.encode_utf16().collect();
        prop_assert_eq!(decode(name.as_bytes(), page), Ok(units.clone()));
        let ending = if name.ends_with(['/', '\\']) { Ending::Separator } else { Ending::Name };
        prop_assert_eq!(ending_of(&units), ending);
        prop_assert_eq!(resolve_ending(name.as_bytes(), page, &here), resolve(name.as_bytes(), page, &here).map(|path| (path, ending)));
        let place: usize = current.iter().map(|part| part.len().saturating_add(1)).sum();
        let rest = vec![0x61; long];
        prop_assert_eq!(within_max_path(&rest, &here), format!("C:{}\\{}", "x".repeat(place), "a".repeat(long)).len() <= MAX_PATH_CHARS);
    }

    /// 使えない文字を含む名前は断り、含まない部分は断らない。
    #[test]
    fn forbidden_units_are_refused(unit in 0u16..0x80, before in "[a-m]{1,4}") {
        let mut units: Vec<u16> = before.encode_utf16().collect();
        units.push(unit);
        units.push(0x61);
        let refused = resolve_units(&units, &root()) == Err(PathError::Guest(WinError::INVALID_NAME));
        prop_assert_eq!(refused, forbidden(unit));
        prop_assert_eq!(forbidden(unit), unit < 0x20 || "<>\"|?*".encode_utf16().any(|other| other == unit));
    }
}
