//! JPEG の塊。初めの走査の前の応用の塊と注釈をファイルの順に、その後に量子化の表を並べる。

use std::rc::Rc;

use sake_num::{Absent, OrAbsent as _};

use super::super::Fault;
use super::super::jpeg::{ORDER, SIGNATURE};
use super::{exif, xmp, Block, Entry, Item, Kind, Name, Value, block, text, unknown};

/// 塊。
///
/// # 契約
/// - 後: 応用の塊と注釈、1 番の量子化の表、0 番の量子化の表 @test(blocks_match_windows)
pub(super) fn blocks(data: &[u8]) -> Vec<Entry> {
    let mut found = Vec::new();
    let mut tables = [None, None];
    let mut rest = data.get(SIGNATURE.len()..).absent(Absent::PastEnd, &[]);
    // 名乗りの三つ目のバイトは初めの印の頭。
    let mut marked = true;
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        if byte == 0xff {
            marked = true;
            continue;
        }
        if !std::mem::take(&mut marked) || byte == 0 {
            continue;
        }
        let marker = byte;
        if matches!(marker, 0x01 | 0xd0..=0xd8) {
            continue;
        }
        let Some((&length, _)) = rest.split_first_chunk::<2>() else { break };
        let body = rest.get(2..usize::from(u16::from_be_bytes(length))).absent(Absent::PastEnd, &[]);
        match marker {
            0xd9 | 0xda => break,
            0xfe => found.push(block(Kind::Com, vec![("TextEntry", Value::Text(text(body)))])),
            0xe0..=0xef => found.push(application(marker, length, body)),
            0xdb => quants(body, &mut tables),
            _ => {}
        }
        rest = rest.get(body.len().saturating_add(2)..).absent(Absent::PastEnd, &[]);
    }
    let [luminance, chrominance] = tables;
    for (kind, table) in [(Kind::Chrominance, chrominance), (Kind::Luminance, luminance)] {
        if let Some(table) = table {
            found.push(block(kind, vec![("TableEntry", Value::Shorts(table))]));
        }
    }
    found
}

/// XMP の APP1 の名乗り。
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// 印 `marker` の応用の塊。
///
/// # 契約
/// - 後: JFIF は値を読み、14 バイトに足りなければ `Pixels`、小さい絵が足りなければ `Short`。Exif は [`exif::block`]、XMP は [`xmp::block`]、拡張の XMP と Photoshop は `Unmeasured`、ほかは印から後の全て @test(blocks_match_windows)
fn application(marker: u8, length: [u8; 2], body: &[u8]) -> Entry {
    match marker {
        0xe0 if body.starts_with(b"JFIF\0") => jfif(body),
        0xe1 if body.starts_with(b"Exif\0\0") => exif::block(body.get(6..).absent(Absent::PastEnd, &[])),
        0xe1 if body.starts_with(XMP) => xmp::block(body.get(XMP.len()..).absent(Absent::PastEnd, &[])),
        0xe1 if body.starts_with(b"http://ns.adobe.com/") => Entry::Unmeasured,
        0xed if body.starts_with(b"Photoshop 3.0\0") => Entry::Unmeasured,
        _ => unknown(&[&[0xff, marker], &length, body].concat()),
    }
}

/// JFIF の見出し。
///
/// # 契約
/// - 後: 番号の名前の七つの値。14 バイトに足りなければ `Pixels`、小さい絵が足りなければ `Short` @test(blocks_match_windows)
fn jfif(body: &[u8]) -> Entry {
    let Some((&[_, _, _, _, _, major, minor, unit, x1, x0, y1, y0, across, down], small)) = body.split_first_chunk::<14>() else {
        return Entry::Broken(Fault::Pixels);
    };
    let Some(small) = small.get(..usize::from(across).wrapping_mul(usize::from(down)).wrapping_mul(3)) else { return Entry::Broken(Fault::Short) };
    let values = [
        Value::Short(u16::from_be_bytes([major, minor])),
        Value::Byte(unit),
        Value::Short(u16::from_be_bytes([x1, x0])),
        Value::Short(u16::from_be_bytes([y1, y0])),
        Value::Byte(across),
        Value::Byte(down),
        Value::Blob(small.to_vec()),
    ];
    let items = (0..).zip(values).map(|(number, value)| Item { name: Name::Number(number), value }).collect();
    Entry::Block(Rc::new(Block { kind: Kind::App0, items, broken: false, unread: None }))
}

/// 量子化の表の塊から、0 番と 1 番の表を拾う。
///
/// # 契約
/// - 後: 塊に揃っている 0 番と 1 番の表は、左上から行の順の 64 の値に置き換わる @test(blocks_match_windows)
#[flux_rs::spec(fn(&[u8], &mut [Option<Vec<u16>>; 2]))]
fn quants(body: &[u8], tables: &mut [Option<Vec<u16>>; 2]) {
    let mut rest = body;
    while let Some((&head, after)) = rest.split_first() {
        let width = if head >= 16 { 2 } else { 1 };
        let Some((given, left)) = after.split_at_checked(64_usize.wrapping_mul(width)) else { return };
        rest = left;
        let mut table = vec![0; 64];
        for (value, place) in given.chunks_exact(width).zip(ORDER) {
            if let Some(to) = table.get_mut(place) {
                *to = value.iter().fold(0, |sum: u16, &byte| sum.wrapping_shl(8) | u16::from(byte));
            }
        }
        if let Some(to) = tables.get_mut(usize::from(head & 15)) {
            *to = Some(table);
        }
    }
}
