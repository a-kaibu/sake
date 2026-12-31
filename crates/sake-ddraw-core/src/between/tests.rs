use proptest::prelude::*;
use sake_raster::surface::plane::Format;

use super::{Cloth, Fold, Shape, Side, Way, painted, way, window};
use crate::wire::PixelFormat;

proptest! {
    #[test]
    fn ddraw_a_pixel_copy_keeps_the_format(flags in any::<u32>(), video in any::<bool>(), raw in any::<u32>()) {
        let described = PixelFormat { size: 32, flags, four_cc: 0, bits: 16, masks: [0; 4] };
        let side = Side { described, format: Format::Rgb565, video, texture: false };
        let shape = Shape { level: true, whole: true, aligned: true, keyed: false, mirrored: false, fold: Fold::Apart };
        let copied = way(&side, &side, shape);
        let kept = !matches!(copied, Ok(Way::Window { .. } | Way::Nothing));
        prop_assert!(kept);
        prop_assert_eq!(side.cloth(), Cloth::Color);
        prop_assert!(side.sampled());
        let shown = matches!(window(&side, shape), Ok(Way::Window { .. }));
        prop_assert!(shown);
        prop_assert_eq!(painted(&side, raw), Ok(raw));
    }
}
