use super::*;

proptest::proptest! {
    #[test]
    fn hls_stays_in_range(color in proptest::num::u32::ANY) {
        let hls = rgb_to_hls(color);
        for value in [hls.hue, hls.luminance, hls.saturation] {
            proptest::prop_assert!(i64::from(value) <= HLS_MAX);
        }
    }

    #[test]
    fn colourless_needs_the_undefined_hue(hue in proptest::num::u16::ANY, luminance in 0_u16..=240) {
        let [red, green, blue, high] = hls_to_rgb(Hls { hue, luminance, saturation: 0 }).to_le_bytes();
        proptest::prop_assert!(red == green && green == blue && high == 0);
        proptest::prop_assert!(hue == 160 || red == 0);
    }

    #[test]
    fn no_change_keeps_the_colour(color in proptest::num::u32::ANY, scaled in proptest::bool::ANY) {
        proptest::prop_assert_eq!(adjust_luma(color, Change { amount: 0, scaled }), color);
    }
}
