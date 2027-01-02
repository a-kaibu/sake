//! 初期化ファイルの読み方の試験と、書いてから読む性質。

use super::{Change, Pair, Refusal, Section, find_section, fit_list, fit_text, parse, parse_int, rewrite, same_name, trim, unquote};
use super::answer::{Ask, Edit, answer, case_of, edited};
use crate::cases::Kernel32Case;
use crate::codepage::CodePage;
use sake_winapi::encoding::Encoding;
use proptest::prelude::*;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn written(text: &str, section: &str, key: Option<&str>, value: Option<&str>) -> Vec<u16> {
    let (section, key, value) = (units(section), key.map(units), value.map(units));
    rewrite(&units(text), Change { section: &section, key: key.as_deref(), value: value.as_deref() }).unwrap_or_default()
}

#[test]
fn profile_lines_follow_the_measured_rules() {
    assert_eq!(trim(&units(" \tab c\t ")), units("ab c").as_slice());
    assert_eq!(unquote(&units("\"x\"")), (units("x").as_slice(), true));
    assert_eq!(unquote(&units("\"x")), (units("\"x").as_slice(), false));
    assert_eq!(same_name(&units("Main"), &units("mAIN")), Ok(true));
    assert_eq!(same_name(&units("Main"), &units("Mainx")), Ok(false));
    let sections = parse(&units("; c\r\n[ A ]\r\nk = \"v\" \r\nnone\r\n;h=1\r\nk=second\r\n[a]\r\nz=1\r\n[B]\r\nend=x")).unwrap_or_default();
    assert_eq!(sections.len(), 3);
    let value = |section: &str, key: &str| find_section(&sections, &units(section)).ok().flatten().and_then(|section| section.pair(&units(key)).ok().flatten()).map(|pair| pair.value.clone());
    assert_eq!(value("a", "K"), Some(units("v")));
    assert_eq!(value("a", "z"), None);
    assert_eq!(value("B", "end"), Some(units("x")));
    assert_eq!(parse(&units("[A]\nk=v")), Err(Refusal::BareLineFeed));
    assert_eq!(parse(&units("k=v\r\n[A]")).map(|sections| sections.len()), Ok(1));
    assert_eq!(parse(&units(" [A]")), Err(Refusal::IndentedSection));
    assert_eq!(parse(&units(" ;x")), Err(Refusal::IndentedComment));
}

#[test]
fn profile_writes_follow_the_measured_rules() {
    assert_eq!(written("", "Ski", Some("sSL"), Some("1")), units("[Ski]\r\nsSL=1\r\n"));
    assert_eq!(written("[Main]\r\na=1\r\n\r\n; c\r\n[B]\r\n", "main", Some("d"), Some("4")), units("[Main]\r\na=1\r\nd=4\r\n\r\n; c\r\n[B]\r\n"));
    assert_eq!(written("[Main]\r\n  a  =  1  ", "Main", Some("A"), Some("10")), units("[Main]\r\n  a  =10  \r\n"));
    assert_eq!(written("[Main]\r\na=1\r\n\r\n[B]\r\nc=3\r\n", "Main", None, None), units("\r\n[B]\r\nc=3\r\n"));
    assert_eq!(written("[Main]\r\na=1", "Main", Some("zz"), None), units("[Main]\r\na=1\r\n"));
    assert_eq!(written("", "Main", Some("a"), None), units(""));
}

/// 名前。短いので、大文字と小文字だけの違いや重なりがよく出る。
fn name() -> impl Strategy<Value = String> {
    "[abAB]{1,2}"
}

/// 引用符も `=` も空白も入る値。
fn value() -> impl Strategy<Value = String> {
    "[x \"'=;]{0,4}"
}

/// ファイルの行。
fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => (name(), "[ \t]{0,2}", value()).prop_map(|(key, gap, value)| format!("{gap}{key}{gap}={gap}{value}{gap}")),
        1 => Just(String::new()),
        1 => Just("; k=1".to_owned()),
        1 => name(),
        2 => name().prop_map(|name| format!("[ {name}\t]")),
    ]
}

/// 節から始まる、読めるファイル。
fn file() -> impl Strategy<Value = String> {
    (name(), proptest::collection::vec(line(), 0..12), any::<bool>()).prop_map(|(first, lines, ended)| {
        let text = std::iter::once(format!("[{first}]")).chain(lines).collect::<Vec<_>>().join("\r\n");
        if ended { format!("{text}\r\n") } else { text }
    })
}

/// 節 `section` の鍵 `key` の、読んだ組。
fn read(sections: &[Section], section: &[u16], key: &[u16]) -> Option<Pair> {
    find_section(sections, section).ok().flatten().and_then(|section| section.pair(key).ok().flatten()).cloned()
}

/// `sections` の、最初の節 `section` の最初の鍵 `key` を除いた全ての組 (節の順、鍵の順)。
fn others(sections: &[Section], section: &[u16], key: &[u16]) -> Vec<Pair> {
    let target = sections.iter().position(|one| same_name(&one.name, section) == Ok(true));
    sections.iter().enumerate().flat_map(|(at, one)| {
        let skipped = if Some(at) == target { one.pairs.iter().position(|pair| same_name(&pair.key, key) == Ok(true)) } else { None };
        one.pairs.iter().enumerate().filter(move |(index, _)| Some(*index) != skipped).map(|(_, pair)| pair.clone())
    }).collect()
}

proptest! {
    /// 書いた値は、前後の空白と囲む引用符を除いて読め、他の組は順も中身も変わらない。もう一度書いても変わらない。
    #[test]
    fn a_written_value_is_read_back_and_the_rest_stays(text in file(), section in name(), key in name(), value in value()) {
        let (before, section, key, value) = (units(&text), units(&section), units(&key), units(&value));
        let change = Change { section: &section, key: Some(&key), value: Some(&value) };
        let after = rewrite(&before, change).unwrap();
        let (old, new) = (parse(&before).unwrap(), parse(&after).unwrap());
        let (kept, quoted) = unquote(trim(&value));
        prop_assert_eq!(read(&new, &section, &key), Some(Pair { key: read(&old, &section, &key).map_or_else(|| key.clone(), |pair| pair.key), value: kept.to_vec(), quoted }));
        prop_assert_eq!(others(&new, &section, &key), others(&old, &section, &key));
        prop_assert!(after.ends_with(&[0x0D, 0x0A]));
        if value.last() != Some(&0x20) {
            prop_assert_eq!(rewrite(&after, change), Ok(after));
        }
    }

    /// 鍵を消すとその組だけが無くなり、節を消すとその節だけが無くなる。
    #[test]
    fn erasing_removes_only_the_named(text in file(), section in name(), key in name()) {
        let (before, section, key) = (units(&text), units(&section), units(&key));
        let old = parse(&before).unwrap();
        let erased = parse(&rewrite(&before, Change { section: &section, key: Some(&key), value: None }).unwrap()).unwrap();
        prop_assert_eq!(erased.iter().flat_map(|one| one.pairs.clone()).collect::<Vec<_>>(), others(&old, &section, &key));
        let left = parse(&rewrite(&before, Change { section: &section, key: None, value: None }).unwrap()).unwrap();
        let mut wanted = old.clone();
        if let Some(at) = old.iter().position(|one| same_name(&one.name, &section) == Ok(true)) {
            wanted.remove(at);
        }
        prop_assert_eq!(left, wanted);
    }

    /// どんな文字の並びでも、読み書きは止まらずに答えるか断る。
    #[test]
    fn any_text_is_answered_or_refused(text in proptest::collection::vec(prop_oneof![Just(0x0D_u16), Just(0x0A), Just(0x5B), Just(0x5D), Just(0x3D), Just(0x3B), Just(0x20), any::<u16>()], 0..24)) {
        let parsed = parse(&text);
        let written = rewrite(&text, Change { section: &[0x61], key: Some(&[0x62]), value: None });
        prop_assert!(parsed.is_ok() || written.is_err());
        // 小数点や単位の後は読まず、読んだ所までの数を答える。
        prop_assert_eq!(parse_int(&[&[0x34, 0x32, 0x2E], text.as_slice()].concat()), Ok(42));
    }

    /// 入れ物に書くバイトは大きさを超えず、0 で終わり、入れたときだけ全体がある。
    #[test]
    fn fitted_text_stays_in_the_buffer(names in proptest::collection::vec("[a-z]{1,4}", 1..4), size in 2_u32..20) {
        let names: Vec<Vec<u8>> = names.into_iter().map(String::into_bytes).collect();
        let list = fit_list(&names, size).unwrap();
        prop_assert!(list.units.len() <= sake_num::host_len(size) && list.units.ends_with(&[0, 0]));
        let all: Vec<u8> = names.iter().flat_map(|name| [name.as_slice(), &[0]].concat()).collect();
        prop_assert_eq!(list.whole, all.len().saturating_add(2) <= sake_num::host_len(size));
        let first = names.first().unwrap();
        let text = fit_text(first, size).unwrap();
        prop_assert!(text.units.len() <= sake_num::host_len(size));
        prop_assert_eq!(text.whole, first.len().saturating_add(1) < sake_num::host_len(size));
    }

    /// 書いた中身は A 版と W 版でそのまま読め、UTF-16 の印のあるファイルは印を保ち、UTF-16BE の印は断る。
    #[test]
    fn edited_contents_are_answered(value in "[a-z]{1,12}") {
        let edit = Edit { section: units("s"), key: Some(units("k")), value: Some(units(&value)) };
        let data = edited(b"", &edit, CodePage::Western).unwrap();
        let ask = |chars| Ask::Text { section: Some(edit.section.clone()), key: edit.key.clone(), default: Vec::new(), size: 64, chars };
        let wide: Vec<u8> = value.bytes().chain([0]).flat_map(|byte| [byte, 0]).collect();
        prop_assert_eq!(answer(Some(&data), &ask(Encoding::Ansi), CodePage::Western).unwrap().bytes, value.bytes().chain([0]).collect::<Vec<_>>());
        prop_assert_eq!(&answer(Some(&data), &ask(Encoding::Wide), CodePage::Western).unwrap().bytes, &wide);
        let marked = edited(&[0xFF, 0xFE], &edit, CodePage::Western).unwrap();
        prop_assert!(marked.starts_with(&[0xFF, 0xFE, 0x0D, 0, 0x0A, 0]));
        prop_assert_eq!(&answer(Some(&marked), &ask(Encoding::Wide), CodePage::Western).unwrap().bytes, &wide);
        prop_assert_eq!(edited(&[0xFE, 0xFF], &edit, CodePage::Western), Err(Kernel32Case::ProfileUnicodeFile));
        prop_assert_ne!(case_of(Refusal::NulInFile), case_of(Refusal::EmptyKey));
    }
}
