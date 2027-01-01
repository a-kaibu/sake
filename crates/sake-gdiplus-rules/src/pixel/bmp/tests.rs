//! 書くファイルの性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::{Heading, Row, Saving, dropped_row, header, per_meter, row_bytes, saving};
use crate::pixel::format::PixelFormat;

/// 保存を測った色の並び。
fn formats() -> impl Strategy<Value = PixelFormat> {
    prop_oneof![Just(PixelFormat::Index8), Just(PixelFormat::Rgb565), Just(PixelFormat::Rgb24), Just(PixelFormat::Argb32), Just(PixelFormat::Argb1555), Just(PixelFormat::Argb64)]
}

proptest! {
    #[test]
    fn the_header_tells_the_size_of_the_file(format in formats(), width in 0_u32..4096, height in 0_u32..4096) {
        let written = saving(format, width.saturating_mul(4));
        let Saving::Written { bits, .. } = written else { return Err(TestCaseError::fail("保存できる並び")) };
        let width = width.saturating_mul(4);
        let row = row_bytes(Row { width, bits }).ok_or_else(|| TestCaseError::fail("行の幅"))?;
        let pixels = row.saturating_mul(height);
        let colors = [[0, 0, 0, 255]; 256];
        let bytes = header(&Heading { size: (width, height), bits, format, colors: &colors, dpi: [Real::of(96.0); 2], pixels }).ok_or_else(|| TestCaseError::fail("頭"))?;
        let total = bytes.get(2..6).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        let offset = bytes.get(10..14).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        prop_assert_eq!(total, u32::try_from(bytes.len()).ok().and_then(|head| head.checked_add(pixels)));
        prop_assert_eq!(offset, u32::try_from(bytes.len()).ok());
    }

    #[test]
    fn rows_are_whole_words_holding_the_pixels(width in 0_u32..100_000, bits in prop_oneof![Just(1_u32), Just(4), Just(8), Just(16), Just(24), Just(32), Just(64)]) {
        let row = row_bytes(Row { width, bits }).ok_or_else(|| TestCaseError::fail("行の幅"))?;
        let needed = u64::from(width).saturating_mul(u64::from(bits));
        let held = u64::from(row).saturating_mul(8);
        prop_assert_eq!(row % 4, 0);
        prop_assert!(held >= needed);
        prop_assert!(held < needed.saturating_add(32));
    }

    #[test]
    fn a_meter_count_is_near_the_dots(dpi in 1.0_f32..10000.0) {
        let meter = f64::from(per_meter(Real::of(dpi)));
        prop_assert!((meter * 0.0254 - f64::from(dpi)).abs() <= 0.013);
    }

    #[test]
    fn dropping_alpha_keeps_only_the_colour(value in any::<u16>()) {
        let opaque = dropped_row(&(value | 0x8000).to_le_bytes(), 1);
        let clear = dropped_row(&(value & 0x7fff).to_le_bytes(), 1);
        prop_assert_eq!(&opaque, &clear);
        prop_assert_eq!(opaque.map(|row| row.len()), Some(3));
    }
}
