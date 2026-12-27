use proptest::prelude::*;

use super::{Read, plan};

/// 小さい方からの TIFF。`ifds` は初めの IFD を位置 8 に置いた並びで、`(項目, 次の IFD の位置)`。後に `tail`。
fn tiff(ifds: &[(&[(u16, u16, u32, u32)], u32)], tail: usize) -> Vec<u8> {
    let mut data = b"II*\0\x08\0\0\0".to_vec();
    for (entries, next) in ifds {
        data.extend_from_slice(&u16::try_from(entries.len()).unwrap_or(0).to_le_bytes());
        for &(tag, kind, count, value) in *entries {
            data.extend_from_slice(&tag.to_le_bytes());
            data.extend_from_slice(&kind.to_le_bytes());
            data.extend_from_slice(&count.to_le_bytes());
            data.extend_from_slice(&value.to_le_bytes());
        }
        data.extend_from_slice(&next.to_le_bytes());
    }
    data.extend(std::iter::repeat_n(7, tail));
    data
}

/// 読みの並びを `(位置, 大きさ)` にする。
fn reads(data: &[u8]) -> Option<(Vec<(u32, u32)>, Option<u32>)> {
    let found = plan(data)?;
    Some((found.reads.iter().map(|&Read { at, len }| (at, len)).collect(), found.failure))
}

/// 実機の Windows で測った読みの並び。一行に一つのファイルで、`名前 TIFF 読み HRESULT`。
const WINDOWS: &str = include_str!("windows.txt");

/// 16 進の列のバイト。
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).filter_map(|pair| core::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect()
}

#[test]
fn every_measured_file_is_read_as_on_windows() {
    let mut measured = 0_u32;
    for line in WINDOWS.lines() {
        let mut fields = line.split(' ');
        let (Some(name), Some(data), Some(trace), Some(result)) = (fields.next(), fields.next(), fields.next(), fields.next()) else { continue };
        let expected: Vec<(u32, u32)> = trace
            .split(',')
            .filter_map(|read| read.split_once(':'))
            .filter_map(|(at, len)| at.parse().ok().zip(len.parse().ok()))
            .collect();
        let failure = u32::from_str_radix(result.trim_start_matches("0x"), 16).ok().filter(|&result| result != 0);
        // 別の読み手の項目を持つファイルは、読む順を測っていない。
        let found = reads(&unhex(data));
        if name == "s-xp" {
            assert_eq!(found, None, "{name}");
            continue;
        }
        assert_eq!(found, Some((expected, failure)), "{name}");
        measured = measured.saturating_add(1);
    }
    assert!(measured > 60, "{measured}");
}

#[test]
fn ifds_are_read_in_the_order_of_windows() {
    // 初めの IFD (8) が GPS (50)、Exif (68)、8 バイトの値 (86) を持ち、次の IFD は無い。
    let first: &[(u16, u16, u32, u32)] = &[(0x8825, 4, 1, 50), (0x8769, 4, 1, 68), (0x11a, 5, 1, 86)];
    let gps: &[(u16, u16, u32, u32)] = &[(1, 2, 2, 0)];
    let exif: &[(u16, u16, u32, u32)] = &[(0x9000, 7, 4, 0)];
    let data = tiff(&[(first, 0), (gps, 0), (exif, 0)], 8);
    assert_eq!(
        reads(&data),
        Some((vec![(0, 8), (8, 2), (46, 4), (8, 2), (10, 12), (50, 2), (52, 12), (64, 4), (22, 12), (34, 12), (46, 4), (86, 8), (68, 2), (70, 12), (82, 4)], None)),
    );
}

#[test]
fn large_values_are_read() {
    let entries: &[(u16, u16, u32, u32)] = &[(0x10f, 2, 5, 26), (0x110, 3, 3, 31), (0x111, 4, 2, 37), (0x112, 3, 1, 6)];
    let data = tiff(&[(entries, 0)], 90);
    let (found, failure) = reads(&data).unwrap_or_default();
    assert_eq!((found.get(found.len().saturating_sub(3)..), failure), (Some(&[(26, 5), (31, 6), (37, 8)][..]), None));
}

#[test]
fn broken_files_fail_as_on_windows() {
    let exif = |at| tiff(&[(&[(0x8769, 4, 1, at)], 0)], 0);
    let files: [(Vec<u8>, Option<u32>); 10] = [
        (Vec::new(), Some(0x8898_2f72)),
        (b"II*\0".to_vec(), Some(0x8898_2f72)),
        (b"XX*\0\x08\0\0\0\0\0\0\0\0\0".to_vec(), Some(0x8898_2f63)),
        (b"II*\0\xf0\0\0\0\0\0\0\0\0\0".to_vec(), Some(0x8007_0057)),
        (b"II*\0\x08\0\0\0\x09\0\x12\x01\x03\0".to_vec(), Some(0x8898_2f60)),
        (b"II*\0\x08\0\0\0\0\0".to_vec(), Some(0x8898_2f72)),
        (exif(4000), Some(0x8898_2f05)),
        (exif(0), Some(0x8898_2f63)),
        // 壊れた GPS の IFD は、読めた所まででやめて続ける。
        (tiff(&[(&[(0x8825, 4, 1, 4000)], 0)], 0), None),
        // 中身の外の次の IFD は読まない。
        (tiff(&[(&[], 500)], 0), None),
    ];
    for (data, failure) in files {
        assert_eq!(plan(&data).and_then(|plan| plan.failure), failure, "{data:?}");
    }
}

#[test]
fn unmeasured_shapes_are_refused() {
    assert_eq!(plan(&tiff(&[(&[(0x02bc, 1, 4, 0)], 0)], 0)), None);
    // Exif の IFD (26) が GPS の IFD を指す形。
    let exif: &[(u16, u16, u32, u32)] = &[(0x8825, 4, 1, 26)];
    assert_eq!(plan(&tiff(&[(&[(0x8769, 4, 1, 26)], 0), (exif, 0)], 0)), None);
}

proptest! {
    #[test]
    fn reads_stay_inside_the_data(entries in proptest::collection::vec((0_u16..3, 0_u16..15, 0_u32..20, 0_u32..200), 0..6), next in 0_u32..100, tail in 0_usize..100, pointer in 0_u32..3) {
        let entries: Vec<(u16, u16, u32, u32)> = entries
            .into_iter()
            .map(|(tag, kind, count, value)| ([0x10f, 0x8825, 0x8769].get(usize::from(tag)).copied().unwrap_or(0), if pointer == 0 { kind } else { 4 }, if tag == 0 { count } else { 1 }, value))
            .collect();
        let data = tiff(&[(&entries, next)], tail);
        if let Some(found) = plan(&data) {
            let size = u64::try_from(data.len()).unwrap_or(0);
            prop_assert!(found.reads.iter().all(|read| u64::from(read.at).saturating_add(u64::from(read.len)) <= size));
        }
    }
}
