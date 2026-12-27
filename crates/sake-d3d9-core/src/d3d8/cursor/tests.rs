use super::{Copied, SIDE, Screen, Source, scaled, show};
use proptest::collection::vec;
use sake_raster::geom::Point;
use proptest::prelude::{ProptestConfig, any, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn a_spot_inside_stays_inside(at in 0u32..4096, side in 0u32..13) {
        let side = 1u32 << side;
        let spot = scaled(at & side.wrapping_sub(1), SIDE, side);
        prop_assert!(spot.is_some_and(|spot| spot < SIDE));
    }

    #[test]
    fn only_opaque_texels_show(texels in vec(any::<u32>(), 1024)) {
        let made = Source { width: 32, height: 32, hot: Point { x: 31, y: 0 } }.picture(&texels);
        prop_assert!(made.is_some());
        if let Some(made) = made {
            prop_assert_eq!(made.hot, Point { x: 31, y: 0 });
            for (at, (texel, color)) in (0u32..).zip(texels.iter().zip(&made.colors)) {
                let solid = texel >> 24 == 0xFF;
                prop_assert_eq!(*color, if solid { *texel } else { 0 });
                let byte = made.and.get(usize::try_from(at >> 3).unwrap_or_default()).copied().unwrap_or_default();
                prop_assert_eq!(byte & (0x80 >> (at & 7)) == 0, solid);
            }
        }
        prop_assert_eq!(Source { width: 32, height: 32, hot: Point { x: 32, y: 0 } }.picture(&texels), None);
    }

    #[test]
    fn the_screen_lands_in_the_top_left(screen in vec(any::<u8>(), 16), alpha in any::<u8>()) {
        let mut pixels = vec![7u8; 48];
        show(Screen { pixels: &screen, width: 2 }, Copied { pixels: &mut pixels, pitch: 16, alpha });
        for (at, byte) in (0u32..).zip(pixels) {
            let (column, row, lane) = ((at >> 2) & 3, at >> 4, at & 3);
            let wanted = if column < 2 && row < 2 {
                let from = row.wrapping_mul(8).wrapping_add(column.wrapping_mul(4)).wrapping_add(lane);
                if lane == 3 { Some(alpha) } else { screen.get(usize::try_from(from).unwrap_or_default()).copied() }
            } else {
                Some(7)
            };
            prop_assert_eq!(Some(byte), wanted);
        }
    }
}
