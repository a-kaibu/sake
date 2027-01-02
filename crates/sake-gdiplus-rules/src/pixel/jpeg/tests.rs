use proptest::prelude::*;

use sake_geom::Size;

use super::*;

const FORMATS: [PixelFormat; 7] = [PixelFormat::Rgb24, PixelFormat::Rgb32, PixelFormat::Argb32, PixelFormat::Pargb32, PixelFormat::Rgb555, PixelFormat::Rgb565, PixelFormat::Argb1555];

proptest! {
    #[test]
    fn a_row_has_three_bytes_a_pixel(format in prop::sample::select(FORMATS.to_vec()), width in 1_u32..20, source in prop::collection::vec(any::<u8>(), 80)) {
        prop_assert_eq!(row(format, &source, width).map(|row| row.len()), Some(sake_num::host_len(width.saturating_mul(3))));
    }

    #[test]
    fn a_file_starts_and_ends_as_a_jpeg(width in 1_u32..20, height in 1_u32..20, value in any::<i32>()) {
        let rows = vec![0; sake_num::host_len(width.saturating_mul(height).saturating_mul(3))];
        let file = file(Size { width, height }, [Real::of(96.0); 2], Quality::from_value(value), &rows).ok_or_else(|| TestCaseError::fail("書けない"))?;
        prop_assert_eq!(file.get(..2), Some([0xff, 0xd8].as_slice()));
        prop_assert_eq!(file.get(file.len().saturating_sub(2)..), Some([0xff, 0xd9].as_slice()));
    }

    #[test]
    fn only_one_long_is_a_quality(number in 0_u32..4, kind in 0_u32..8) {
        let expected = if number == 1 && kind == 4 { Entry::Quality } else { Entry::Invalid };
        prop_assert_eq!(entry(Parameter { id: QUALITY, number, kind }), expected);
    }
}
