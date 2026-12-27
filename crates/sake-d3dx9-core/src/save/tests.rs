//! 画像の保存の試験。

use proptest::prelude::*;

use super::*;

const FORMATS: [Format; 10] = [Format::A8R8G8B8, Format::X8R8G8B8, Format::R5G6B5, Format::X1R5G5B5, Format::A1R5G5B5, Format::A4R4G4B4, Format::A8, Format::L8, Format::A8L8, Format::A2B10G10R10];

fn picture() -> impl Strategy<Value = (Format, Size<u32>, Vec<u8>)> {
    (proptest::sample::select(FORMATS.to_vec()), 0u32..9, 0u32..9).prop_flat_map(|(format, width, height)| {
        let bytes = line(format, width).saturating_mul(usize::clamped(height));
        (Just(format), Just(Size { width, height }), proptest::collection::vec(any::<u8>(), bytes))
    })
}

#[test]
fn containers_of_the_file_formats() {
    let held: Vec<_> = (0u32..9).map(Container::of).collect();
    assert_eq!(held, [Some(Container::Bmp), None, Some(Container::Tga), None, Some(Container::Dds), None, Some(Container::Bmp), None, None]);
}

proptest! {
    #[test]
    fn rows_of_a_source(width in 0u32..64, height in 0u32..64) {
        let size = Size { width, height };
        let plain = Source::of(21).unwrap().rows(size, 0);
        prop_assert_eq!((plain.line, plain.height), (width.saturating_mul(4), height));
        let blocks = Source::of(Codec::Dxt1.code()).unwrap().rows(size, 0);
        prop_assert_eq!((blocks.line, blocks.height), (width.max(1).div_ceil(4).saturating_mul(8), height.div_ceil(4)));
        prop_assert_eq!(Source::of(20), None);
    }

    #[test]
    fn packing_drops_the_gaps((line, gap, height) in (1u32..8, 0u32..4, 1u32..8)) {
        let pitch = line.saturating_add(gap);
        let row = |y: u32| (0..pitch).map(move |x| u8::try_from(x.saturating_add(y)).unwrap());
        let bytes: Vec<u8> = (0..height).flat_map(row).collect();
        let kept: Vec<u8> = (0..height).flat_map(|y| row(y).take(usize::clamped(line))).collect();
        prop_assert_eq!(packed(Rows { pitch, line, height }, &bytes), kept);
    }

    #[test]
    fn unpacked_blocks_fill_the_size((width, height) in (1u32..12, 1u32..12)) {
        let size = Size { width, height };
        let rows = vec![0u8; usize::clamped(Codec::Dxt1.row_bytes(width).saturating_mul(height.div_ceil(4)))];
        let made = unpacked(Codec::Dxt1, Level { size, rows: &rows }, 0x027F).unwrap();
        prop_assert_eq!(made.len(), usize::clamped(width.saturating_mul(height).saturating_mul(4)));
    }

    #[test]
    fn a_bitmap_says_its_length((format, size, rows) in picture()) {
        let file = bmp(format, Level { size, rows: &rows }).unwrap();
        let said = length(file.len()).to_le_bytes();
        prop_assert_eq!(file.get(2..6), Some(said.as_slice()));
        prop_assert!(file.ends_with(&[0, 0]));
    }

    #[test]
    fn a_targa_holds_every_pixel((format, size, rows) in picture()) {
        let file = tga(format, Level { size, rows: &rows });
        let pixels = usize::clamped(size.width.saturating_mul(size.height));
        let held = usize::from(file.get(16).copied().unwrap() / 8);
        prop_assert_eq!(file.len(), pixels.saturating_mul(held).saturating_add(31));
    }

    #[test]
    fn a_surface_file_keeps_every_level((format, size, rows) in picture()) {
        let level = Level { size, rows: &rows };
        let file = dds(Stored::Plain(format), &[level, level]).unwrap();
        prop_assert_eq!(file.len(), rows.len().saturating_mul(2).saturating_add(128));
    }
}
