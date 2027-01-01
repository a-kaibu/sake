//! 資源の DIB の見出し。

use proptest::prelude::*;

use super::{Dib, HEAD, resource_dib, resource_palette};
use crate::pixel::format::PixelFormat;

fn header(words: &[(usize, u32)]) -> [u8; HEAD] {
    let mut head = [0; HEAD];
    for &(at, value) in words {
        head[at..][..4].copy_from_slice(&value.to_le_bytes());
    }
    head
}

proptest! {
    #[test]
    fn the_table_and_the_bits_follow_the_header(width in 1u32..4000, height in -4000i32..4000, bits in prop_oneof![Just(1u32), Just(4), Just(8)], used in 0u32..3) {
        prop_assume!(height != 0);
        let head = header(&[(0, 40), (4, width), (8, height.cast_unsigned()), (12, 1 | bits << 16), (32, used)]);
        let Dib::Loaded(layout) = resource_dib(&head) else { return Err(TestCaseError::fail("並びが無い")) };
        let colors = if used == 0 { 1 << bits } else { used };
        prop_assert_eq!((layout.size.width, layout.size.height, layout.colors, layout.bits_at), (width, height.unsigned_abs(), colors, colors.saturating_mul(4).saturating_add(40)));
    }

    #[test]
    fn missing_colors_are_black(table in proptest::collection::vec(any::<u8>(), 0..40)) {
        let palette = resource_palette(PixelFormat::Index4, &table);
        prop_assert_eq!(palette.colors.len(), 16);
        for (at, color) in palette.colors.iter().enumerate() {
            let expected = table.as_chunks::<4>().0.get(at).map_or(0xff00_0000, |entry| u32::from_le_bytes([entry[0], entry[1], entry[2], 0xff]));
            prop_assert_eq!(*color, expected);
        }
        prop_assert!(resource_palette(PixelFormat::Rgb24, &table).colors.is_empty());
    }
}

#[test]
fn unmeasured_headers_are_not_loaded() {
    for head in [header(&[(0, 108)]), header(&[(0, 40), (4, 1), (8, 1), (12, 1 | 8 << 16), (16, 1)]), header(&[(0, 40), (4, 0), (8, 1), (12, 1 | 8 << 16)])] {
        assert_eq!(resource_dib(&head), Dib::Unmeasured);
    }
    let bitfields = header(&[(0, 40), (4, 1), (8, 1), (12, 1 | 32 << 16), (16, 3), (40, 0x00ff_0000), (44, 0xff00), (48, 0xff)]);
    assert_eq!(resource_dib(&bitfields), Dib::Invalid);
}
