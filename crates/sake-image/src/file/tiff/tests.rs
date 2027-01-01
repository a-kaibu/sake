//! TIFF の読み方の試験。

use proptest::prelude::*;

use super::packed::Compression;
use super::widen::widened;
use super::{named, read};
use crate::file::{Color, Container, File, Profiles, Unread, colors};
use crate::{Depth, Format};

/// 札 (番号, 種類, 値) の並び。
type Tags<'a> = &'a [(u16, u16, &'a [u32])];
/// 絵の形式、解像度と一行。
type Row<'a> = (Format, [f64; 2], &'a [u8]);

/// 札 (番号, 種類, 値) のページを一つ持つ、小さい桁からのファイル。帯の場所の札 273 は `strip` の位置にする。
fn tiff(tags: &[(u16, u16, &[u32])], strip: &[u8]) -> Vec<u8> {
    let mut file = b"II*\0".to_vec();
    file.extend_from_slice(&0_u32.to_le_bytes());
    let start = u32::try_from(file.len()).unwrap();
    file.extend_from_slice(strip);
    let mut entries = Vec::new();
    for &(tag, kind, values) in tags.iter().chain(&[(273, 4, &[start][..])]) {
        let mut bytes = Vec::new();
        for &value in values {
            if kind == 3 {
                bytes.extend_from_slice(&u16::try_from(value).unwrap().to_le_bytes());
            } else {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        let count = u32::try_from(if kind == 5 { values.len() / 2 } else { values.len() }).unwrap();
        if bytes.len() > 4 {
            let at = u32::try_from(file.len()).unwrap();
            file.extend_from_slice(&bytes);
            bytes = at.to_le_bytes().to_vec();
        }
        bytes.resize(4, 0);
        entries.extend_from_slice(&tag.to_le_bytes());
        entries.extend_from_slice(&kind.to_le_bytes());
        entries.extend_from_slice(&count.to_le_bytes());
        entries.extend_from_slice(&bytes);
    }
    let at = u32::try_from(file.len()).unwrap();
    file[4..8].copy_from_slice(&at.to_le_bytes());
    file.extend_from_slice(&u16::try_from(entries.len() / 12).unwrap().to_le_bytes());
    file.extend_from_slice(&entries);
    file.extend_from_slice(&0_u32.to_le_bytes());
    file
}

#[test]
fn only_tiffs_are_read_as_tiffs() {
    assert!(named(b"II*\0") && named(b"MM\0*"));
    assert!(!named(b"II\xbc\0") && !named(b"MM*\0"));
}

/// 一つ目の絵の形式、解像度と `y` 行目。
fn first_row(file: &[u8], y: u32) -> (Format, [f64; 2], Vec<u8>) {
    let picture = read(file).unwrap().0.remove(0);
    (picture.format, picture.resolution, picture.pixels.unwrap().row(y).to_vec())
}

/// 1 ビットの索引の色の絵の形式とパレット。
fn indexed_colors() -> (Format, Vec<u32>) {
    let colors = [0_u32, 0x1234, 0, 0xffff, 0xabcd, 0];
    let file = tiff(&[(256, 3, &[8]), (257, 3, &[1]), (262, 3, &[3]), (320, 3, &colors)], &[0x0f]);
    let picture = read(&file).unwrap().0.remove(0);
    (picture.format, picture.palette.unwrap().colors().to_vec())
}

#[test]
fn tiff_pages_are_decoded() {
    // 札の並びと帯、読む行、答え。解釈の札の無い灰色は裏返し、差で書いた行は左から足す。
    let cases: [(Tags, &[u8], u32, Row); 3] = [
        (&[(256, 3, &[2]), (257, 3, &[1]), (258, 3, &[8, 8, 8]), (262, 3, &[2]), (277, 3, &[3]), (282, 5, &[300, 1]), (283, 5, &[100, 2])], &[1, 2, 3, 4, 5, 6], 0, (Format::Bgr24, [300.0, 50.0], &[3, 2, 1, 6, 5, 4])),
        (&[(256, 3, &[2]), (257, 3, &[2]), (258, 3, &[8]), (278, 3, &[2])], &[1, 2, 3, 4], 1, (Format::Gray8, [96.0; 2], &[252, 251])),
        (&[(256, 3, &[3]), (257, 3, &[1]), (258, 3, &[8]), (259, 3, &[32946]), (262, 3, &[1]), (317, 3, &[2]), (279, 4, &[11])], &[0x78, 0x9c, 0x63, 0x64, 0x64, 0x04, 0x00, 0x00, 0x0a, 0x00, 0x04], 0, (Format::Gray8, [96.0; 2], &[1, 2, 3])),
    ];
    for (tags, strip, y, (format, resolution, row)) in cases {
        assert_eq!(first_row(&tiff(tags, strip), y), (format, resolution, row.to_vec()));
    }
    assert_eq!(indexed_colors(), (Format::Index(Depth::One), vec![0xff00_00ab, 0xff12_ff00]));
}

#[test]
fn tiles_are_placed_side_by_side() {
    // 16×16 のタイル二つ。左は 1、右は 2。帯の代わりに 273 の位置をタイルの始まりにも使う。
    let pixels = [[1_u8; 256], [2; 256]].concat();
    let mut file = tiff(&[(256, 3, &[20]), (257, 3, &[2]), (258, 3, &[8]), (262, 3, &[1]), (322, 3, &[16]), (323, 3, &[16]), (324, 4, &[8, 264])], &pixels);
    let row = first_row(&file, 1).2;
    assert_eq!(row, [[1_u8; 16].as_slice(), &[2; 4]].concat());
    file.truncate(300);
    assert_eq!(read(&file), Err(Unread::Unmeasured));
}

#[test]
fn strips_are_unpacked() {
    assert_eq!(Compression::of(32773).unwrap().unpacked(&[1, 7, 8, 0x80, 0xfe, 9], 5), Ok(vec![7, 8, 9, 9, 9]));
    // 256 (表を空に), 65, 66, 258 ("AB"), 260 (次に入る列 "ABA"), 257。
    let codes = [256_u32, 65, 66, 258, 260, 257];
    let packed = codes.iter().fold(0_u64, |packed, &code| packed << 9 | u64::from(code)) << 10;
    assert_eq!(Compression::Lzw.unpacked(&packed.to_be_bytes(), 7), Ok(b"ABABABA".to_vec()));
    assert_eq!(Compression::Stored.unpacked(&[1, 2, 3], 2), Ok(vec![1, 2]));
}

#[test]
fn unmeasured_tiffs_are_not_read() {
    let tags: &[(u16, u16, &[u32])] = &[(256, 3, &[2]), (257, 3, &[1]), (258, 3, &[8]), (262, 3, &[1])];
    let with = |more: (u16, u16, &'static [u32])| tiff(&[tags, &[more]].concat(), &[1, 2]);
    assert!(read(&tiff(tags, &[1, 2])).is_ok());
    for file in [with((259, 3, &[7])), with((322, 3, &[8])), with((322, 3, &[16])), with((284, 3, &[3])), with((259, 3, &[5])), b"II*\0\0\0\0\0".to_vec(), b"II*\0\xff\0\0\0".to_vec()] {
        assert_eq!(read(&file), Err(Unread::Unmeasured), "{file:?}");
    }
}

proptest! {
    #[test]
    fn only_icons_and_tiffs_are_decoded_alone(head in prop_oneof![Just(&b"II*\0"[..]), Just(&b"MM\0*"[..]), Just(&b"\0\0\x01\0"[..]), Just(&b"BM"[..])], rest in proptest::collection::vec(any::<u8>(), 0..200)) {
        let data = [head, &rest].concat();
        let read = File::decoded_alone(&data);
        prop_assert_eq!(read.is_some(), !head.starts_with(b"BM"));
        if let Some(Ok(file)) = read {
            prop_assert!(matches!(file.container, Container::Tiff | Container::Ico) && !file.pictures.is_empty());
        }
    }
}

#[test]
fn tiff_pages_list_their_colors() {
    // 帯の場所に、色の空間 1 の Exif の目録を置く。
    let space: &[u8] = &[1, 0, 0x01, 0xa0, 3, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
    let tags: Tags = &[(256, 3, &[2]), (257, 3, &[1]), (258, 3, &[8]), (262, 3, &[1]), (34665, 4, &[8]), (34675, 7, &[7])];
    let data = tiff(tags, space);
    let file = File::decoded_alone(&data).unwrap().unwrap();
    for (frame, held) in [(0, vec![Color::Profile(vec![7]), Color::Exif(1)]), (1, Vec::new())] {
        assert_eq!(file.extras.profiles(frame), Profiles::Listed(u32::try_from(held.len()).unwrap()), "{frame}");
        assert_eq!(colors(Container::Tiff, &data, frame), held);
    }
}

proptest! {
    #[test]
    fn a_repeated_color_tag_is_not_read(tag in prop_oneof![Just(34665_u16), Just(34675)], times in 0_usize..4) {
        let mut tags: Vec<(u16, u16, &[u32])> = vec![(256, 3, &[2]), (257, 3, &[1]), (258, 3, &[8]), (262, 3, &[1])];
        tags.extend(std::iter::repeat_n((tag, 3, &[1_u32][..]), times));
        prop_assert_eq!(read(&tiff(&tags, &[1, 2])).is_ok(), times < 2);
    }
}

#[test]
fn planes_are_woven_into_pixels() {
    // 幅 2 の RGB。赤、緑、青の面の順の帯。
    let file = tiff(&[(256, 3, &[2]), (257, 3, &[1]), (258, 3, &[8, 8, 8]), (262, 3, &[2]), (277, 3, &[3]), (278, 3, &[1]), (284, 3, &[2]), (273, 4, &[8, 10, 12])], &[1, 2, 3, 4, 5, 6]);
    assert_eq!(first_row(&file, 0).2, [5, 3, 1, 6, 4, 2]);
}

proptest! {
    #[test]
    fn two_bit_rows_are_widened(row in proptest::collection::vec(any::<u8>(), 2..4), width in 1_usize..9, scale in prop_oneof![Just(1_u8), Just(5)]) {
        let wide = widened(&row, width, scale);
        prop_assert_eq!(wide.len(), width.saturating_mul(4).div_ceil(8));
        // 元の値の並びと広げた値の並び。
        let values = row.iter().flat_map(|&byte| [byte >> 6, (byte >> 4) & 3, (byte >> 2) & 3, byte & 3]);
        let mut held = wide.iter().flat_map(|&byte| [byte >> 4, byte & 0xf]);
        for value in values.take(width) {
            prop_assert_eq!(held.next(), Some(value.saturating_mul(scale)));
        }
    }
}
