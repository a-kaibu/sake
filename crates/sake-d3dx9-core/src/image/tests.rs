//! 画像の見出しの読み方の性質。

use crate::texture::Kind;
use proptest::collection::vec;
use proptest::prelude::{Just, any, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{FileFormat, Info, info, png};
use crate::samples::config;

/// 24 ビットの BMP の 1 行のバイト数 (詰め物を含む)。
fn stride(width: u32) -> u32 {
    width.saturating_mul(3).div_ceil(4).saturating_mul(4)
}

/// 24 ビットの BMP。画素は 0。
fn bmp(width: u32, height: u32) -> Vec<u8> {
    let size = stride(width).saturating_mul(height).saturating_add(54);
    let mut out = b"BM".to_vec();
    for word in [size, 0, 54, 40, width, height] {
        out.extend(word.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.resize(usize::try_from(size).expect("収まる"), 0);
    out
}

/// A8R8G8B8 の DDS。画素は 0。
fn dds(width: u32, height: u32, mips: u32) -> Vec<u8> {
    let pixels: u32 = (0..mips).map(|level| width.unbounded_shr(level).max(1).saturating_mul(height.unbounded_shr(level).max(1)).saturating_mul(4)).sum();
    let mut words = [0u32; 32];
    words[0] = u32::from_le_bytes(*b"DDS ");
    (words[3], words[4], words[7], words[19], words[20], words[22]) = (height, width, mips, 32, 0x41, 32);
    words[23..27].copy_from_slice(&[0x00FF_0000, 0xFF00, 0xFF, 0xFF00_0000]);
    let mut out: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    out.resize(out.len().saturating_add(usize::try_from(pixels).expect("収まる")), 0);
    out
}

#[test]
fn a_flat_picture_has_one_level() {
    let found = Info::flat(3, 2, 21, FileFormat::Png);
    assert_eq!(found.words(), [3, 2, 1, 1, 21, Kind::Flat.resource(), 3]);
}

#[test]
fn crc_of_iend() {
    assert_eq!(png::crc(b"IEND"), 0xAE42_6082);
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn only_chained_paletted_bitmaps_lose_their_palette(format in any::<u32>(), chained in any::<bool>(), file in prop_oneof![Just(FileFormat::Bmp), Just(FileFormat::Dib), Just(FileFormat::Png)], paletted in any::<bool>()) {
        let format = if paletted { 41 } else { format };
        let found = Info { width: 4, height: 4, depth: 1, mips: 1, format, resource: Kind::Flat, file };
        let dropped = chained && format == 41 && file != FileFormat::Png;
        prop_assert_eq!(found.loaded_format(chained), if dropped { 22 } else { format });
    }

    /// どのバイト列でも答える。名乗りのある形式は中身が乱れていても同じ。
    #[test]
    fn no_bytes_make_it_panic(
        head in prop_oneof![
            Just(Vec::new()), Just(b"BM".to_vec()), Just(b"\x89PNG\r\n\x1a\n".to_vec()), Just(vec![0xFF, 0xD8, 0xFF]),
            Just(b"DDS ".to_vec()), Just(b"P6\n".to_vec()), Just(b"PF\n".to_vec()), Just(b"#?RADIANCE\n".to_vec()),
        ],
        tail in vec(any::<u8>(), 0..200),
    ) {
        let data: Vec<u8> = head.into_iter().chain(tail).collect();
        let found = info(&data);
        prop_assert!(found.is_none_or(|found| found.mips >= 1 && found.depth >= 1));
    }

    /// BMP は最後の行の詰め物を除く全部が要る。
    #[test]
    fn bmp_needs_all_but_the_last_padding(width in 1u32..9, height in 1u32..5) {
        let mut data = bmp(width, height);
        data[2..6].fill(0);
        let padding = usize::try_from(stride(width).saturating_sub(width.saturating_mul(3))).expect("収まる");
        let need = data.len().saturating_sub(padding);
        prop_assert_eq!(info(&data[..need]).map(|found| (found.width, found.height)), Some((width, height)));
        prop_assert_eq!(info(&data[..need.saturating_sub(1)]), None);
    }

    /// DDS は全部の段の画素が要る。
    #[test]
    fn dds_needs_every_level(width in 1u32..20, height in 1u32..20, mips in 1u32..7) {
        let data = dds(width, height, mips);
        prop_assert_eq!(info(&data).map(|found| (found.width, found.mips)), Some((width, mips)));
        prop_assert_eq!(info(&data[..data.len().saturating_sub(1)]), None);
    }

    /// P6 は、足りない画素のデータがちょうど画素の境目で終わると失敗する。
    #[test]
    fn ppm_stops_only_between_pixels(width in 1u32..5, height in 1u32..5, held in 0usize..80) {
        let mut data = format!("P6\n{width} {height}\n255\n").into_bytes();
        data.resize(data.len().saturating_add(held), 7);
        let full = usize::try_from(width.saturating_mul(height).saturating_mul(3)).expect("収まる");
        prop_assert_eq!(info(&data).is_some(), held >= full || held.rem_euclid(3) != 0);
    }

    /// TGA は色の表まであればよい。
    #[test]
    fn tga_needs_only_the_palette(entries in 1u16..300, identifier in 0u8..10) {
        let mut data = vec![identifier, 1, 1, 0, 0];
        data.extend(entries.to_le_bytes());
        data.extend([24, 0, 0, 0, 0, 5, 0, 3, 0, 8, 0]);
        data.resize(usize::from(entries).saturating_mul(3).saturating_add(usize::from(identifier)).saturating_add(18), 0);
        prop_assert_eq!(info(&data).map(|found| found.format), Some(41));
        prop_assert_eq!(info(&data[..data.len().saturating_sub(1)]), None);
    }
}
