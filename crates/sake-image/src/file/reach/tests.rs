//! 見出しを読んだ後の位置の試験。Windows の記録は guest/wicreach.golden と guest/wicparts.golden で、ファイルの作り方は guest/wicmade.h と同じ。

use super::super::tests::{guest_file, number};
use crate::File;

/// 読まれないはずのバイトの数。
const TAIL: usize = 9000;
/// 一画素の絵の区画。
const SHOT: &[u8] = b"\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0";

/// 塊の境に置く GIF の作り。
fn part(name: &str) -> &'static [u8] {
    match name {
        "control" => b"\x21\xf9\x04\0\x09\0\0\0",
        "repeats" => b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0",
        "other" => b"\x21\xff\x0bMINE OWN1.0\x03\x01\0\0\x02\x05\x06\0",
        "named" => b"\x21\xff\x05SHORT\x03\x01\0\0\0",
        "plain" => b"\x21\x01\x0c\0\0\0\0\x01\0\x01\0\x08\x08\x01\0\x02hi\0",
        "note" => b"\x21\xfe\x05hello\x03you\0",
        "colored" => b"\x2c\0\0\0\0\x01\0\x01\0\x81\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x02\x02\x44\x01\0",
        "shot" => SHOT,
        _ => panic!("{name}"),
    }
}

/// 合わせて `total` バイトの、一つ 200 バイトまでの GIF の注釈。
fn notes(mut total: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while total != 0 {
        let size = if total <= 200 { total } else if total - 200 < 5 { 195 } else { 200 };
        out.extend([0x21, 0xfe, u8::try_from(size - 4).unwrap()]);
        out.resize(out.len() + size - 4, 0x7a);
        out.push(0);
        total -= size;
    }
    out
}

/// 合わせて `total` バイトの、一つ `most` バイトまでの JPEG の注釈。
fn marks(mut total: usize, most: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while total != 0 {
        let size = if total <= most { total } else if total - most < 4 { most - 4 } else { most };
        out.extend([0xff, 0xfe]);
        out.extend(u16::try_from(size - 2).unwrap().to_be_bytes());
        out.resize(out.len() + size - 4, 0x7a);
        total -= size;
    }
    out
}

/// 記録の名前と位置のファイル。
fn made(name: &str, edge: usize) -> Vec<u8> {
    let (jpeg, gif) = (guest_file("jpeg"), guest_file("gif"));
    let mut data;
    if let Some(style) = name.strip_prefix("jpeg-") {
        let scan = jpeg.windows(2).position(|pair| pair == [0xff, 0xda]).unwrap();
        let head = scan + 2 + usize::from(u16::from_be_bytes([jpeg[scan + 2], jpeg[scan + 3]]));
        data = [&jpeg[..20], &marks(edge - head, if style == "many" { 1000 } else { 60000 }), &jpeg[20..]].concat();
    } else {
        data = gif[..25].to_vec();
        if name == "gif-second" {
            data.extend(SHOT);
        }
        if name.starts_with("gif-") {
            data.extend(notes(edge - 10 - data.len()));
        } else {
            data.extend(notes(edge - data.len()));
            data.extend(part(name));
        }
        data.extend(SHOT);
        data.push(0x3b);
    }
    data.resize(data.len() + TAIL, 0);
    data
}

#[test]
fn headers_are_read_as_windows() {
    let goldens = [include_str!("../../../../../guest/wicreach.golden"), include_str!("../../../../../guest/wicparts.golden")];
    let mut lines = goldens.iter().flat_map(|golden| golden.lines()).map(|line| line.trim_end_matches('\r'));
    let mut count = 0;
    while let Some(line) = lines.next() {
        let (name, rest) = line.split_once(" edge=").unwrap();
        let (edge, _) = rest.split_once(' ').unwrap();
        let file = File::read(&made(name, usize::try_from(number(edge)).unwrap())).unwrap();
        let mut place = || lines.next().and_then(|line| line.split_once(" at=")).map(|(_, at)| u64::from(number(at)));
        assert_eq!(place(), file.rest, "{line}");
        let ended = place();
        assert_eq!(ended, if name.starts_with("jpeg-") { file.rest } else { file.scan.end.map(|end| end.first) }, "{line}");
        lines.next().unwrap();
        lines.next().unwrap();
        lines.next().unwrap();
        count += 1;
    }
    assert_eq!(count, 304);
}

#[test]
fn places_never_go_back() {
    // 途中で終わる GIF の、位置の並び。
    let whole = made("gif-second", 8193);
    for len in (60..whole.len()).step_by(97) {
        let Ok(file) = File::read(&whole[..len]) else { continue };
        let places: Vec<u64> = file.scan.shots.iter().copied().chain(file.scan.end.map(|end| end.first)).collect();
        assert!(places.is_sorted() && places.iter().all(|&place| place <= len as u64), "{len} {places:?}");
        assert_eq!(file.scan.shots.len(), file.pictures.len());
    }
}
