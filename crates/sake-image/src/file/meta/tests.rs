//! 塊の並びと値の読み方の試験。Windows の記録は guest/wickinds.golden。

mod queries;
mod xmp;

use sake_ordered::BTreeSet;
use std::fmt::Write;

use super::{Block, Entry, Found, GifPart, Item, Kind, Meta, Miss, Name, Place, Value};
use crate::file::tests::{code, files, number, sections, text, value};
use crate::{Container, File, Label, Unread};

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
            Name::Property(_) | Name::Index(_) => String::from_utf8(item.name.spelled().split_off(1)).unwrap(),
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
            Value::Number(scalar, value) => number(u32::from(scalar.kind()), u32::try_from(value & u64::from(u32::MAX)).unwrap()),
            Value::Numbers(scalar, bytes) => format!("vt=0x{:08x} {}", 0x1000 | u32::from(scalar.kind()), head(bytes.iter().copied())),
            Value::Texts(texts) => format!("vt=0x0000101e {}", count(texts.len())),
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
    let golden = concat!(include_str!("../../../../../guest/wickinds.golden"), include_str!("../../../../../guest/wicexif.golden"), include_str!("../../../../../guest/wicexthumb.golden"), include_str!("../../../../../guest/wicexnest.golden"), include_str!("../../../../../guest/wicxmpfile.golden"));
    let mut seen = Vec::new();
    for line in golden.lines() {
        let Some((guid, place)) = line.trim().strip_prefix("container=0x00000000 ").and_then(|rest| rest.split_once(' ')) else { continue };
        let name = match place.rsplit(['/', ']']).next().unwrap().trim() {
            // Exif の中の塊は、場所では番号で書かれる。
            "{ushort=0}" => "ifd",
            "{ushort=34665}" => "exif",
            "{ushort=34853}" => "gps",
            "{ushort=1}" => "thumb",
            "{ushort=40965}" => "interop",
            // XMP の中の塊は、場所では値の名前で書かれる。
            "dc:title" => "xmpalt",
            "dc:creator" => "xmpseq",
            "dc:subject" => "xmpbag",
            "xmp:q" => "xmpstruct",
            name => name,
        };
        if let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) {
            assert_eq!(text(kind.guid()), guid, "{name}");
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
    }
    assert_eq!(seen.len(), Kind::ALL.len());
}

/// `tags` の SHORT の項目と次の IFD の位置 `next` を持つ、小さい桁からの TIFF。
fn exif(tags: &[u16], next: u32) -> Entry {
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend(u16::try_from(tags.len()).unwrap().to_le_bytes());
    for tag in tags {
        tiff.extend(tag.to_le_bytes());
        tiff.extend([3, 0, 1, 0, 0, 0, 6, 0, 0, 0]);
    }
    tiff.extend(next.to_le_bytes());
    super::exif::block(&tiff)
}

#[test]
fn a_broken_offset_is_unmeasured() {
    assert!(matches!(exif(&[274, 296], 0), Entry::Block(_)));
    // 次の IFD、番号の順でない項目、別の読み手が読む番号、外を指す位置。
    // 次の IFD が指す先が壊れているもの。
    for entry in [exif(&[274], 9000), exif(&[700], 0), super::exif::block(b"II*\0\xff\0\0\0"), super::exif::block(b"XX")] {
        assert_eq!(entry, Entry::Unmeasured);
    }
}

#[test]
fn unread_parts_are_unmeasured() {
    let head = *b"GIF89a\x01\0\x01\0\x80\0\0";
    let parts = [GifPart::Unread, GifPart::Shot([0, 0, 0, 0, 1, 0, 1, 0, 0])];
    let whole = Meta::gif(head, parts.iter().copied(), None);
    assert_eq!(whole.entries.iter().filter(|entry| **entry == Entry::Unmeasured).count(), 1);
    let picture = Meta::gif(head, parts.iter().copied(), Some(0));
    assert_eq!(picture.entries.len(), 2);
}

#[test]
fn pending_parts_are_read_when_asked() {
    let head = *b"GIF89a\x01\0\x01\0\x80\0\0";
    let parts = [GifPart::Pending { label: Label::Comment, index: 0 }, GifPart::Pending { label: Label::Application, index: 1 }, GifPart::Pending { label: Label::Image, index: 2 }];
    let picture = Meta::gif(head, parts.iter().copied(), Some(0));
    let pending: Vec<Option<u32>> = picture.entries.iter().map(|entry| match entry {
        Entry::Block(block) => block.unread,
        Entry::Broken(_) | Entry::Unmeasured => panic!("塊でない"),
    }).collect();
    assert_eq!(pending, [Some(2)]);
    let whole = Meta::gif(head, parts.iter().copied(), None);
    let pending: Vec<Option<u32>> = whole.entries.iter().filter_map(|entry| match entry {
        Entry::Block(block) => Some(block.unread),
        Entry::Broken(_) | Entry::Unmeasured => None,
    }).collect();
    assert_eq!(pending, [None, Some(0), Some(1)]);
}

#[test]
fn thumbnails_are_read() {
    let Entry::Block(app) = exif(&[274], 8) else { panic!("塊でない") };
    let thumb = app.items.iter().find(|item| item.name == Name::Number(1));
    assert!(matches!(thumb, Some(item) if matches!(&item.value, Value::Block(block) if block.kind == Kind::Thumb && block.items.len() == 1)));
}

#[test]
fn entries_are_listed_by_number_without_repeats() {
    let Entry::Block(app) = exif(&[296, 274, 296, 270], 0) else { panic!("塊でない") };
    let Some(Item { value: Value::Block(image), .. }) = app.items.first() else { panic!("IFD が無い") };
    let names: Vec<&Name> = image.items.iter().map(|item| &item.name).collect();
    assert_eq!(names, [&Name::Number(270), &Name::Number(274), &Name::Number(296)]);
}
