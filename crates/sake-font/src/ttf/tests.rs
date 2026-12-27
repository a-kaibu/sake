//! グリフの輪郭の読み方。

use super::{Part, Reader, Ttf, composite, glyph_of, glyph_offset, instructions, outline, parse, segments, tables_at};
use crate::sysface::kerning_at;
use proptest::prelude::*;

/// 一つの輪郭で四つの点のグリフ。座標の差の四つの書き方 (前と同じ・16 ビット・負の 1 バイト・正の 1 バイト) を全て使い、
/// 二つ目の点は曲線の外の制御点。命令は一つ (0x20)。
const GLYPH: [u8; 24] = [0, 1, 0, 0, 0, 0, 1, 44, 0, 10, 0, 3, 0, 1, 0x20, 0x31, 0x20, 0x27, 0x15, 1, 44, 10, 10, 10];

#[test]
fn the_packed_coordinates_are_decoded() {
    let (bbox, contours) = outline(&GLYPH).unwrap();
    assert_eq!(bbox, (0, 0, 300, 10));
    let points: Vec<Vec<(i16, i16, bool)>> = contours.iter().map(|contour| contour.iter().map(|point| (point.x, point.y, point.on)).collect()).collect();
    assert_eq!(points, [[(0, 0, true), (300, 0, false), (290, 10, true), (290, 0, true)]]);
    assert_eq!(instructions(&GLYPH), Some([0x20].as_slice()));
    // 途中で切れたグリフと複合のグリフは読まない。
    assert!((0..GLYPH.len()).all(|len| outline(GLYPH.get(..len).unwrap()).is_none()));
    assert!(outline(&[0xFF; 24]).is_none());
}

/// 形式 4 の副表一つの文字対応表。`parts` は区間ごとの (初めの字、終わりの字、グリフの番号との差)。
fn table(parts: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut words: Vec<u16> = vec![0, 1, 3, 1, 0, 12, 4, 0, 0, u16::try_from(parts.len().strict_mul(2)).unwrap(), 0, 0, 0];
    words.extend(parts.iter().map(|part| part.1));
    words.push(0);
    words.extend(parts.iter().map(|part| part.0));
    words.extend(parts.iter().map(|part| part.2));
    words.extend(parts.iter().map(|_| 0));
    words.into_iter().flat_map(u16::to_be_bytes).collect()
}

#[test]
fn the_segments_are_kept_apart() {
    // 続いた二つの区間 (0x30 と 0x31-0x33) をつながず、終わりの印の区間は数えない。
    let bytes = table(&[(0x30, 0x30, 1), (0x31, 0x33, 1), (0xFFFF, 0xFFFF, 1)]);
    assert_eq!(segments(Reader { bytes: &bytes }), Some(vec![(0x30, 1), (0x31, 3)]));
    // 0x32 のグリフが 0 番になる区間。
    let holed = table(&[(0x31, 0x33, 0u16.wrapping_sub(0x32)), (0xFFFF, 0xFFFF, 1)]);
    assert_eq!(segments(Reader { bytes: &holed }), None);
    assert_eq!(segments(Reader { bytes: &bytes[..40] }), None);
}

/// 送り幅の無い (numberOfHMetrics が 0 の) フォントは、全てのグリフを幅 0 とみなさずに断る。
#[test]
fn a_font_without_advances_is_refused() {
    let advances = |metrics: u16, hmtx: &[u8], count| {
        let mut hhea = [0; 36];
        hhea[34..].copy_from_slice(&metrics.to_be_bytes());
        super::horizontal_advances(&Reader { bytes: &hhea }, Reader { bytes: hmtx }, count)
    };
    assert_eq!(advances(2, &[1, 0, 0, 0, 2, 0, 0, 0], 4), Some(vec![0x100, 0x200, 0x200, 0x200]));
    assert_eq!(advances(3, &[1, 0, 0, 0, 2, 0, 0, 0], 2), Some(vec![0x100, 0x200]));
    assert_eq!(advances(0, &[], 0), Some(vec![]));
    assert_eq!(advances(0, &[1, 0, 0, 0], 4), None);
}

/// 複合のグリフの部品の位置・倍率・旗と、全体の命令を読むこと。点を合わせる部品と単純なグリフは断ること。
#[test]
fn the_composite_parts_keep_their_places() {
    let words = |values: &[u16]| values.iter().flat_map(|value| value.to_be_bytes()).collect::<Vec<u8>>();
    // 輪郭の数 -1、箱 (-5 0 0 0)、部品: 語の位置と丸めと USE_MY_METRICS と続きあり、バイトの位置と倍率と命令あり。
    let mut bytes = words(&[0xFFFF, 0xFFFB, 0, 0, 0, 0x0227, 7, 0xFFFF, 300, 0x010A, 9]);
    bytes.extend([0xFE, 4]);
    bytes.extend(words(&[0x2000, 2]));
    bytes.extend([0x10, 0x11]);
    let composite = super::composite(&bytes).unwrap();
    assert_eq!(composite.left, -5);
    assert_eq!(composite.parts, [
        super::Part { glyph: 7, offset: [-1, 300], scale: [0x4000, 0x4000], round: true, own_metrics: true },
        super::Part { glyph: 9, offset: [-2, 4], scale: [0x2000, 0x2000], round: false, own_metrics: false },
    ]);
    assert_eq!(composite.code, [0x10, 0x11]);
    assert_eq!(super::composite(&words(&[0xFFFF, 0, 0, 0, 0, 0x0000, 1, 0])), None);
    assert_eq!(super::composite(&words(&[1, 0, 0, 0, 0])), None);
    assert_eq!(super::composite(&bytes[..bytes.len() - 1]), None);
}

/// ビッグエンディアンの語の並び。
fn words(values: &[u16]) -> Vec<u8> {
    values.iter().flat_map(|value| value.to_be_bytes()).collect()
}

/// 輪郭 `contours` と命令 `code` の単純なグリフ。座標の差は全て 16 ビットで書く。
fn simple(contours: &[Vec<(i16, i16, bool)>], code: &[u8]) -> Vec<u8> {
    let mut bytes = words(&[u16::try_from(contours.len()).unwrap(), 0, 0, 0, 0]);
    let mut end = 0_usize;
    for contour in contours {
        end = end.strict_add(contour.len());
        bytes.extend(u16::try_from(end.strict_sub(1)).unwrap().to_be_bytes());
    }
    bytes.extend(u16::try_from(code.len()).unwrap().to_be_bytes());
    bytes.extend(code);
    let points: Vec<(i16, i16, bool)> = contours.concat();
    bytes.extend(points.iter().map(|point| u8::from(point.2)));
    for along in [|point: &(i16, i16, bool)| point.0, |point: &(i16, i16, bool)| point.1] {
        let mut before = 0_i16;
        for point in &points {
            bytes.extend(along(point).wrapping_sub(before).to_be_bytes());
            before = along(point);
        }
    }
    bytes
}

/// 位置と倍率を語で書く部品の複合のグリフ。`code` は全体の命令。
fn joined(left: i16, parts: &[Part], code: &[u8]) -> Vec<u8> {
    let mut bytes = words(&[0xFFFF, left.cast_unsigned(), 0, 0, 0]);
    for (index, part) in parts.iter().enumerate() {
        let last = index.strict_add(1) == parts.len();
        let mut flags = 0x0001 | 0x0002 | 0x0040;
        flags |= if part.round { 0x0004 } else { 0 };
        flags |= if part.own_metrics { 0x0200 } else { 0 };
        flags |= if last { 0x0100 } else { 0x0020 };
        let [x, y] = part.offset.map(i16::cast_unsigned);
        let [across, up] = part.scale.map(i16::cast_unsigned);
        bytes.extend(words(&[flags, part.glyph, x, y, across, up]));
    }
    bytes.extend(u16::try_from(code.len()).unwrap().to_be_bytes());
    bytes.extend(code);
    bytes
}

fn part() -> impl Strategy<Value = Part> {
    (any::<u16>(), any::<[i16; 2]>(), any::<[i16; 2]>(), any::<bool>(), any::<bool>()).prop_map(|(glyph, offset, scale, round, own_metrics)| Part { glyph, offset, scale, round, own_metrics })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn words_are_read_big_endian(bytes in proptest::collection::vec(any::<u8>(), 0..16), at in prop_oneof![0_usize..20, Just(usize::MAX)]) {
        let window = at.checked_add(2).and_then(|end| bytes.get(at..end));
        prop_assert_eq!(Reader { bytes: &bytes }.u16(at), window.map(|pair| u16::from_be_bytes([pair[0], pair[1]])));
    }

    #[test]
    fn a_table_directory_gives_back_its_tables(tables in proptest::collection::vec((any::<[u8; 4]>(), proptest::collection::vec(any::<u8>(), 0..12)), 0..6), lead in 0_usize..8) {
        let mut offset = lead.strict_add(12).strict_add(tables.len().strict_mul(16));
        let mut bytes = vec![0; lead];
        bytes.extend(0x0001_0000_u32.to_be_bytes());
        bytes.extend(words(&[u16::try_from(tables.len()).unwrap(), 0, 0, 0]));
        let mut places = Vec::new();
        for (tag, data) in &tables {
            bytes.extend(tag);
            bytes.extend([0; 4]);
            bytes.extend(u32::try_from(offset).unwrap().to_be_bytes());
            bytes.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
            places.push(offset);
            offset = offset.strict_add(data.len());
        }
        bytes.extend(tables.iter().flat_map(|table| table.1.clone()));
        let read = tables_at(&bytes, lead).unwrap();
        for (tag, _) in &tables {
            let first = tables.iter().position(|table| table.0 == *tag).unwrap();
            prop_assert_eq!(read.position(*tag), places.get(first).copied());
            prop_assert_eq!(read.get(*tag).map(|table| table.bytes), tables.get(first).map(|table| table.1.as_slice()));
        }
    }

    #[test]
    fn kerning_tables_are_found_by_tag(present in any::<[bool; 3]>()) {
        let tags: Vec<&[u8; 4]> = [b"GDEF", b"GPOS", b"kern"].into_iter().zip(present).filter_map(|(tag, there)| there.then_some(tag)).collect();
        let count = u16::try_from(tags.len()).unwrap();
        let mut bytes = words(&[1, 0, count, 0, 0, 0]);
        let mut offset = u32::from(count).strict_mul(16).strict_add(12);
        for tag in &tags {
            bytes.extend(tag.iter().copied().chain([0; 4]).chain(offset.to_be_bytes()).chain(4_u32.to_be_bytes()));
            offset = offset.strict_add(4);
        }
        bytes.extend(tags.iter().flat_map(|tag| tag.iter().copied()));
        let found = kerning_at(&bytes, 0).unwrap();
        prop_assert_eq!(found.gdef, present[0].then_some(b"GDEF".as_slice()));
        prop_assert_eq!(found.gpos, present[1].then_some(b"GPOS".as_slice()));
        prop_assert_eq!(found.pairs, present[2]);
    }

    #[test]
    fn a_simple_glyph_is_read_as_written(contours in proptest::collection::vec(proptest::collection::vec(any::<(i16, i16, bool)>(), 1..8), 1..4), code in proptest::collection::vec(any::<u8>(), 0..16)) {
        let bytes = simple(&contours, &code);
        let (_, read) = outline(&bytes).unwrap();
        let read: Vec<Vec<(i16, i16, bool)>> = read.iter().map(|contour| contour.iter().map(|point| (point.x, point.y, point.on)).collect()).collect();
        prop_assert_eq!(read, contours);
        prop_assert_eq!(instructions(&bytes), Some(code.as_slice()));
    }

    #[test]
    fn a_composite_glyph_is_read_as_written(left in any::<i16>(), parts in proptest::collection::vec(part(), 1..5), code in proptest::collection::vec(any::<u8>(), 0..16)) {
        let bytes = joined(left, &parts, &code);
        let read = composite(&bytes).unwrap();
        prop_assert_eq!((read.left, read.parts, read.code), (left, parts, code.as_slice()));
    }

    #[test]
    fn glyph_offsets_follow_the_form(offsets in proptest::collection::vec(any::<u16>(), 1..8), at in 0_usize..8) {
        let short = words(&offsets);
        let long: Vec<u8> = offsets.iter().flat_map(|offset| u32::from(*offset).to_be_bytes()).collect();
        prop_assert_eq!(glyph_offset(&Reader { bytes: &short }, at, false), offsets.get(at).map(|offset| usize::from(*offset).strict_mul(2)));
        prop_assert_eq!(glyph_offset(&Reader { bytes: &long }, at, true), offsets.get(at).map(|offset| usize::from(*offset)));
    }

    #[test]
    fn disjoint_ranges_are_the_segments(steps in proptest::collection::vec((1_u16..100, 0_u16..20), 1..8)) {
        let mut next = 0_u16;
        let parts: Vec<(u16, u16)> = steps.iter().map(|&(gap, more)| {
            let start = next.strict_add(gap);
            next = start.strict_add(more);
            (start, next)
        }).collect();
        let mut written: Vec<(u16, u16, u16)> = parts.iter().map(|&(start, end)| (start, end, 1)).collect();
        written.push((0xFFFF, 0xFFFF, 1));
        let expected: Vec<(u16, u16)> = parts.iter().map(|&(start, end)| (start, end.strict_sub(start).strict_add(1))).collect();
        prop_assert_eq!(segments(Reader { bytes: &table(&written) }), Some(expected));
    }

    #[test]
    fn a_code_point_has_its_first_glyph_or_zero(cmap in proptest::collection::vec((0_u32..16, any::<u16>()), 0..16), point in 0_u32..16) {
        let font = Ttf { cmap: cmap.clone(), ..Ttf::default() };
        prop_assert_eq!(glyph_of(&font, point), cmap.iter().find(|pair| pair.0 == point).map_or(0, |pair| pair.1));
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
        prop_assert!(parse(&bytes).is_none());
    }
}
