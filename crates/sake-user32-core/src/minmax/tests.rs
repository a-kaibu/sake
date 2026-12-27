use proptest::prelude::*;
use sake_geom::Rect;

use super::track;

proptest! {
    #[test]
    fn sizes_stay_in_the_track_range(left in -1000i32..1000, top in -1000i32..1000, width in -1000i32..4000, height in -1000i32..4000, min in (0i32..500, 0i32..500), extra in (0i32..3000, 0i32..3000)) {
        let max = (min.0.saturating_add(extra.0), min.1.saturating_add(extra.1));
        let mut info = [0u8; 40];
        for (word, value) in info.as_chunks_mut::<4>().0.iter_mut().skip(6).zip([min.0, min.1, max.0, max.1]) {
            *word = value.to_le_bytes();
        }
        let rect = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let got = track(rect, &info).ok_or_else(|| TestCaseError::fail("40 bytes are accepted"))?;
        prop_assert_eq!((got.left, got.top), (left, top));
        prop_assert_eq!(got.right.saturating_sub(got.left), width.clamp(min.0, max.0));
        prop_assert_eq!(got.bottom.saturating_sub(got.top), height.clamp(min.1, max.1));
        prop_assert!(track(rect, &info[..39]).is_none());
    }
}
