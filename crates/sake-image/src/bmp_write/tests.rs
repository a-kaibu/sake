//! 書く BMP の性質。

use proptest::prelude::*;

use super::{Info, Row, header, row_bytes, Alpha, v5_header};

proptest! {
    #[test]
    fn the_header_tells_the_size_of_the_file(masks in 0_usize..4, colors in 0_usize..257, pixels in 0_u32..1_000_000) {
        let masks = [0xff_u32; 4].into_iter().take(masks).collect::<Vec<_>>();
        let colors = vec![[0, 0, 0, 255]; colors];
        let info = Info { width: 1, height: 1, bits: 8, compression: 0, image_size: 0, per_meter: [0; 2], used: 0, important: 0, masks: &masks, colors: &colors };
        let bytes = header(&info, pixels).ok_or_else(|| TestCaseError::fail("頭"))?;
        let total = bytes.get(2..6).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        let offset = bytes.get(10..14).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        prop_assert_eq!(total, u32::try_from(bytes.len()).ok().and_then(|head| head.checked_add(pixels)));
        prop_assert_eq!(offset, u32::try_from(bytes.len()).ok());
        let wide = v5_header(&info, Alpha(0xff00_0000), pixels).ok_or_else(|| TestCaseError::fail("V5 の頭"))?;
        let offset = wide.get(10..14).and_then(|bytes| bytes.try_into().ok()).map(u32::from_le_bytes);
        prop_assert_eq!(offset, u32::try_from(wide.len()).ok());
        prop_assert_eq!(wide.len(), masks.len().saturating_mul(4).saturating_add(138));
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
}
