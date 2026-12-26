//! 大きな元の拡大の性質。

use super::{Picture, enlarged, interpolates};
use crate::geom::Size;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

fn distinct(width: usize, height: usize) -> Picture {
    let pixels = (0..width.saturating_mul(height))
        .map(|i| {
            let [low, high, ..] = u32::try_from(i).unwrap().to_le_bytes();
            [low, high, low.wrapping_add(1)]
        })
        .collect();
    Picture::new(width, pixels).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    #[test]
    fn a_plain_large_source_is_replicated(width in 24_usize..128, extra in 1_usize..32, colour in any::<[u8; 3]>()) {
        let height = 2304_usize.checked_div(width).unwrap().wrapping_add(1).wrapping_add(extra);
        let source = Picture::new(width, vec![colour; width.wrapping_mul(height)]).unwrap();
        prop_assert!(!interpolates(&source));
    }

    #[test]
    fn a_large_source_of_distinct_colours_is_interpolated(width in 24_usize..200, extra in 1_usize..32) {
        prop_assert!(interpolates(&distinct(width, 2304_usize.checked_div(width).unwrap().wrapping_add(1).wrapping_add(extra))));
    }

    #[test]
    fn large_enlargements_have_the_asked_size(across in 2_usize..=8, down in 2_usize..=8) {
        let made = enlarged(&distinct(64, 48), Size { width: across, height: down });
        let size = (made.width(), made.height());
        prop_assert_eq!(size, (64_usize.wrapping_mul(across), 48_usize.wrapping_mul(down)));
    }
}
