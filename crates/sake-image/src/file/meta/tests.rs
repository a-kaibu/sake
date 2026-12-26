//! 塊の並びと値の読み方の試験。Windows の記録は guest/wickinds.golden。

use sake_ordered::BTreeSet;
use std::fmt::Write;

use super::{Block, Entry, Found, Kind, Meta, Miss, Name, Place, Value};
use crate::file::tests::{code, files, number, sections, text, value};
use crate::{Container, File, Unread};

/// 記録の文字列の書き方。印字できない文字は番号にする。
fn shown(units: impl IntoIterator<Item = u16>) -> String {
    units.into_iter().fold(String::new(), |mut out, unit| {
        match u8::try_from(unit) {
            Ok(byte @ 0x20..0x7f) => out.push(char::from(byte)),
            _ => write!(out, "<0x{unit:08x}>").unwrap(),
        }
        out
    })
}

/// 記録と同じく、初めの 80 バイトの 16 進。
fn head(bytes: impl IntoIterator<Item = u8>) -> String {
    text(bytes.into_iter().take(80))
}

fn count(len: usize) -> String {
    format!("0x{len:08x}")
}

/// 塊の値を、記録の行にする。
fn items(block: &Block, depth: usize, out: &mut Vec<String>) {
    let pad = "  ".repeat(depth);
    for item in &block.items {
        let name = match &item.name {
            Name::Word(word) => word.clone(),
            Name::Text(key) => format!("{{str={}}}", shown(key.iter().copied().map(u16::from))),
            Name::Number(at) => format!("{{ushort={at}}}"),
            Name::Nothing => "{}".to_owned(),
        };
        if name.contains("}b") {
            // 閉じ括弧の入った名前は、並べたとおりに尋ねても読めない。
            out.push(format!("{pad}/{name}=0x88982f04"));
            continue;
        }
        let number = |kind: u32, value: u32| format!("vt=0x{kind:08x} 0x00000000:0x{value:08x}");
        let value = match &item.value {
            Value::Empty => "vt=0x00000000 ".to_owned(),
            Value::Flag(flag) => number(11, u32::from(*flag)),
            Value::Byte(byte) => number(17, u32::from(*byte)),
            Value::Short(word) => number(18, u32::from(*word)),
            Value::Long(long) => number(19, *long),
            Value::Bytes(bytes) => format!("vt=0x00001011 {} {}", count(bytes.len()), head(bytes.iter().copied())),
            Value::Shorts(words) => format!("vt=0x00001012 {} {}", count(words.len()), text(words.iter().flat_map(|word| word.to_le_bytes()).take(80))),
            Value::Blob(bytes) => format!("vt=0x00000041 {} {}", count(bytes.len()), head(bytes.iter().copied())),
            Value::Text(bytes) => format!("vt=0x0000001e {}", head(bytes.iter().copied())),
            Value::Wide(units) => format!("vt=0x0000001f {}", shown(units.iter().copied())),
            Value::Block(_) => "vt=0x0000000d reader=0x00000000".to_owned(),
        };
        out.push(format!("{pad}/{name}=0x00000000 {value}"));
        if let Value::Block(inner) = &item.value {
            items(inner, depth.wrapping_add(1), out);
        }
    }
}

/// 塊の並びを、記録の行にする。
fn listed(meta: &Meta) -> Vec<String> {
    let mut out = Vec::new();
    let mut before: Vec<Kind> = Vec::new();
    for entry in &meta.entries {
        let block = match entry {
            Entry::Block(block) => block,
            Entry::Broken(_) => break,
            Entry::Unmeasured => panic!("測っていない塊"),
        };
        let name = block.kind.name();
        let name = match before.iter().filter(|kind| **kind == block.kind).count() {
            0 => name.to_owned(),
            at => format!("[{at}]{name}"),
        };
        out.push(format!("    /{name}=0x00000000 vt=0x0000000d reader=0x00000000"));
        items(block, 3, &mut out);
        before.push(block.kind);
    }
    out
}

/// 記録の、名前の行。
fn recorded(lines: &[&str]) -> Vec<String> {
    let named = lines.iter().filter(|line| line.trim_start().starts_with('/'));
    named.map(|line| line.trim_end_matches('\r').replace(" error=0x00000000", "").replace(" error=0x000000cb", "")).collect()
}

#[test]
fn blocks_match_windows() {
    let mut readers = 0;
    for (name, data, lines) in sections(include_str!("../../../../../guest/wickinds.h"), include_str!("../../../../../guest/wickinds.golden")) {
        let file = match File::read(&data) {
            Ok(file) => file,
            Err(Unread::Fault(fault)) => {
                assert_eq!(value(&lines, "decoder").map(number), Some(code(fault)), "{name}");
                continue;
            }
            Err(Unread::Unmeasured) => panic!("{name}"),
        };
        assert_eq!(value(&lines, "decoder").map(number), Some(0), "{name}");
        // 初めの分は全体、後は絵ごと。
        let parts: Vec<&[&str]> = lines.split(|line| line.starts_with(" number=")).collect();
        assert_eq!(parts.len() - 1, file.pictures.len().min(3), "{name}");
        for (at, part) in parts.iter().enumerate() {
            let meta = Meta::read(&data, file.container, at.checked_sub(1).map(|at| u32::try_from(at).unwrap()));
            assert_eq!(value(part, "reader").map(number), Some(if meta.is_some() { 0 } else { 0x8898_2f81 }), "{name}");
            let Some(meta) = meta else { continue };
            assert_eq!(listed(&meta), recorded(part), "{name} {at}");
            readers += 1;
            // 塊を並べた後の、流れの位置。
            let at = part.iter().rev().find_map(|line| line.trim_end().strip_prefix("  at=")).map(number).unwrap();
            if let Some(end) = meta.end {
                assert_eq!(u64::from(at), end, "{name}");
            }
        }
    }
    assert_eq!(readers, 352);
}

#[test]
fn empty_shots_are_unmeasured() {
    let file = |width| [b"GIF89a\x01\0\x01\0\xf0\x01\x02\x01\x02\x03\x04\x05\x06,\0\0\0\0".as_slice(), &[width, 0, 1, 0, 0, 2, 2, 0x44, 1, 0], b";"].concat();
    let entries = |width| Meta::read(&file(width), crate::Container::Gif, Some(0)).unwrap().entries;
    assert_eq!(entries(0), [Entry::Unmeasured]);
    assert!(matches!(entries(1).as_slice(), [Entry::Block(_)]));
}

#[test]
fn files_without_blocks_have_no_reader() {
    use crate::Container::{Bmp, Gif, Jpeg, Png};
    let has = |container, picture| Meta::read(b"", container, picture).is_some();
    assert_eq!([Bmp, Gif, Jpeg, Png].map(|container| (has(container, None), has(container, Some(0)))), [(false, false), (true, true), (false, true), (false, true)]);
}

#[test]
fn kinds_have_their_own_names() {
    for (at, kind) in Kind::ALL.iter().enumerate() {
        let same = Kind::ALL.iter().position(|other| other.name().eq_ignore_ascii_case(kind.name()));
        assert_eq!(same, Some(at), "{kind:?}");
    }
}

#[test]
fn kinds_have_the_guids_of_windows() {
    let golden = include_str!("../../../../../guest/wickinds.golden");
    let mut seen = Vec::new();
    for line in golden.lines() {
        let Some((guid, place)) = line.trim().strip_prefix("container=0x00000000 ").and_then(|rest| rest.split_once(' ')) else { continue };
        let name = place.rsplit(['/', ']']).next().unwrap().trim();
        if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) {
            assert_eq!(text(kind.guid()), guid, "{name}");
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
    }
    assert_eq!(seen.len(), Kind::ALL.len());
}

/// 記録に書かれた名前。`<0x0000000a>` は文字の番号。
fn unshown(name: &str) -> Vec<u16> {
    let mut out = Vec::new();
    let mut rest = name;
    while let Some(first) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("<0x") {
            let (number, after) = after.split_at(8);
            out.push(u16::from_str_radix(number, 16).unwrap());
            rest = after.strip_prefix('>').unwrap();
        } else {
            out.push(u16::try_from(u32::from(first)).unwrap());
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}

/// 見つからない訳の、Windows の番号。`nested` は塊の中の読み手か。
fn missed(miss: Miss, nested: bool) -> u32 {
    match miss {
        Miss::Slash => if nested { 0x8898_2f92 } else { 0x8898_2f41 },
        Miss::Kind => 0x8898_2f04,
        Miss::Star => 0x8898_2f92,
        Miss::Word => 0x8898_2f90,
        Miss::Index => 0x8898_2f93,
        Miss::Far => 0x8007_0216,
        Miss::Absent => 0x8898_2f40,
        Miss::Argument => 0x8007_0057,
        Miss::Within => 0x8898_2f91,
        Miss::Mismatch => 0x8002_0005,
        Miss::Range => 0x8002_000a,
        Miss::Broken(fault) => code(fault),
        Miss::Unmeasured => panic!("測っていない名前"),
    }
}

/// ANSI のコードページの代わりの、同じ値の一バイトへの変換。
fn latin(units: &[u16]) -> Option<Vec<u8>> {
    units.iter().map(|&unit| u8::try_from(unit).ok()).collect()
}

/// 一行の記録の、名前と答えと残り。
fn answered(line: &str) -> Option<(&str, u32, &str)> {
    line.match_indices("=0x").find_map(|(at, sign)| {
        let (word, rest) = line.get(at..)?.strip_prefix(sign)?.split_at_checked(8)?;
        Some((&line[..at], u32::from_str_radix(word, 16).ok()?, rest))
    })
}

/// 記録の全ての問い合わせを、同じファイルへの答えと比べる。比べた数を返す。
fn asked(golden: &str) -> usize {
    let files = files(include_str!("../../../../../guest/wicstepfiles.h"));
    let mut metas = Vec::new();
    let (mut place, mut count) = (Place::Whole, 0_usize);
    let read = |name: &str, picture| {
        let (_, data) = files.iter().find(|(file, _)| *file == name).unwrap();
        Meta::read(data, File::read(data).unwrap().container, picture)
    };
    for line in golden.lines().map(|line| line.trim_end_matches('\r')) {
        if let Some(name) = line.strip_suffix(" whole") {
            metas = vec![read(name, None)];
        } else if line == "fresh" {
            metas = vec![read("png", Some(0))];
        } else if !line.starts_with(' ') {
            metas = vec![read(line, Some(0))];
        } else if !line.starts_with("  decoder=") {
            let nested = line.starts_with("    ") && !line.starts_with("     /");
            let line = &line[if nested { 4 } else { 2 }..];
            let (name, answer, rest) = answered(line).unwrap();
            let meta = metas[0].as_ref().unwrap();
            if !nested {
                place = Place::Whole;
            }
            let ours = meta.find(place, &unshown(name), &BTreeSet::new(), latin);
            assert_eq!(ours.result.as_ref().map_or_else(|miss| missed(*miss, nested), |_| 0), answer, "{name} {ours:?}");
            assert!(!ours.cleared || rest.contains("error=0x00000000") || rest.contains("error=0x000000cb"), "{name} {rest}");
            match ours.result {
                Ok(Found::Block(inner)) => {
                    assert!(rest.contains("vt=0x0000000d"), "{name}");
                    if !nested {
                        place = inner;
                    }
                }
                Ok(Found::Value(value)) => {
                    let kind = match value {
                        Value::Byte(byte) => format!("vt=0x00000011 0x{byte:08x}"),
                        Value::Short(word) => format!("vt=0x00000012 0x{word:08x}"),
                        Value::Long(long) => format!("vt=0x00000013 0x{long:08x}"),
                        Value::Text(bytes) => format!("vt=0x0000001e {}", String::from_utf8(bytes).unwrap()),
                        Value::Bytes(_) => "vt=0x00001011".to_owned(),
                        Value::Shorts(_) => "vt=0x00001012".to_owned(),
                        Value::Blob(_) => "vt=0x00000041".to_owned(),
                        Value::Wide(_) => "vt=0x0000001f".to_owned(),
                        Value::Empty | Value::Flag(_) | Value::Block(_) => panic!("{name}"),
                    };
                    assert!(rest.contains(&kind), "{name} {rest} {kind}");
                }
                Err(_) => {}
            }
            count = count.wrapping_add(1);
        }
    }
    count
}

#[test]
fn names_are_read_as_windows() {
    assert_eq!(asked(include_str!("../../../../../guest/wicnames.golden")), 2214);
    assert_eq!(asked(include_str!("../../../../../guest/wicnumbers.golden")), 645);
}

#[test]
fn stars_ask_every_block() {
    let files = files(include_str!("../../../../../guest/wicstepfiles.h"));
    let golden = include_str!("../../../../../guest/wicwide.golden");
    let mut metas = Vec::new();
    let mut count = 0;
    for line in golden.lines().map(|line| line.trim_end_matches('\r')).skip_while(|line| *line != "png") {
        if let Some((name, answer, _)) = answered(line) {
            let meta: &Option<Meta> = &metas[0];
            let ours = meta.as_ref().unwrap().find(Place::Whole, &unshown(name.trim_start()), &BTreeSet::new(), latin);
            assert_eq!(ours.result.as_ref().map_or_else(|miss| missed(*miss, false), |_| 0), answer, "{name} {ours:?}");
            count += 1;
        } else {
            let (name, picture) = line.strip_suffix(" whole").map_or((line, Some(0)), |name| (name, None));
            let (_, data) = files.iter().find(|(file, _)| *file == name).unwrap();
            metas = vec![Meta::read(data, File::read(data).unwrap().container, picture)];
        }
    }
    assert_eq!(count, 4 * 18 * 8);
    // 初めの三つの tEXt のうち、名前を持つものを答える。塊ごとに訳が違えば測っていない。
    let text = |key: &[u8], broken| Entry::Block(std::rc::Rc::new(Block { kind: Kind::Text, items: vec![super::Item { name: Name::Text(key.to_vec()), value: Value::Text(key.to_vec()) }], broken }));
    let meta = |broken| Meta { container: Container::Png, entries: vec![text(b"a", false), text(b"b", broken)], end: None };
    let find = |meta: Meta, name: &str| meta.find(Place::Whole, &name.encode_utf16().collect::<Vec<_>>(), &BTreeSet::new(), latin);
    let found = find(meta(false), "/[*]tEXt/b");
    assert_eq!((found.result, found.reached, found.opened), (Ok(Found::Value(Value::Text(b"b".to_vec()))), Some(2), vec![Place::Entry(0), Place::Entry(1)]));
    assert_eq!(find(meta(false), "/[*]tEXt/c").result, Err(Miss::Absent));
    assert_eq!(find(meta(true), "/[*]tEXt/c").result, Err(Miss::Unmeasured));
    assert_eq!(find(meta(false), "/[*][*]tEXt").result, Err(Miss::Unmeasured));
}

#[test]
fn policies_are_unmeasured() {
    let empty = |container| Meta { container, entries: Vec::new(), end: None };
    let miss = |container, place, name: &str| empty(container).find(place, &name.encode_utf16().collect::<Vec<_>>(), &BTreeSet::new(), latin).result;
    assert_eq!(miss(Container::Png, Place::Whole, "System.Title"), Err(Miss::Unmeasured));
    assert_eq!(miss(Container::Jpeg, Place::Whole, "system."), Err(Miss::Unmeasured));
    assert_eq!(miss(Container::Gif, Place::Whole, "System.Title"), Err(Miss::Slash));
    assert_eq!(miss(Container::Png, Place::Whole, "System"), Err(Miss::Slash));
}

proptest::proptest! {
    /// 塊の GUID は種類ごとに違う。
    #[test]
    fn kinds_share_no_guid(one in 0..Kind::ALL.len(), other in 0..Kind::ALL.len()) {
        proptest::prop_assert_eq!(Kind::ALL[one].guid() == Kind::ALL[other].guid(), one == other);
    }

    /// どんな名前で探しても止まらず、塊を答える所は塊を持つ。
    #[test]
    fn found_blocks_can_be_read(name in "(/(\\[(\\*|[0-9]{1,3})\\])?(tEXt|gAMA|cHRM|iTXt|x|\\{str=Title\\}|\\{ushort=0\\}|\\{[*a-z=0-9]{0,6}\\}?)?){0,4}", at in 0..3_usize) {
        let all = files(include_str!("../../../../../guest/wicstepfiles.h"));
        let data = &all.iter().find(|(file, _)| *file == ["png", "jpeg", "gif"][at]).unwrap().1;
        let meta = Meta::read(data, File::read(data).unwrap().container, (at != 2).then_some(0)).unwrap();
        let answer = meta.find(Place::Whole, &name.encode_utf16().collect::<Vec<_>>(), &BTreeSet::new(), latin);
        if let Ok(Found::Block(place)) = answer.result {
            proptest::prop_assert!(meta.block(place).is_some());
        }
        proptest::prop_assert_eq!(meta.block(Place::Whole), None);
    }
}
