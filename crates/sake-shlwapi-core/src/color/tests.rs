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

mod calls_tests {
    use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
    use sake_ordered::BTreeMap;
    use sake_winapi::guest::{Guest, Va};
    use sake_winapi::step::Answer;

    use super::super::calls::{Amount, Color, Flag, Level, color_adjust_luma, color_hls_to_rgb, color_rgb_to_hls};
    use super::super::{Change, Hls, adjust_luma, hls_to_rgb, rgb_to_hls};
    use crate::testing::{place, process};

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(500))]

        #[test]
        fn the_parts_are_written_in_order(color: u32) {
            let mut memory = BTreeMap::new();
            place(&mut memory, Va::new(0x1000), &[0; 6]);
            let answer = color_rgb_to_hls(Guest::new(&mut memory, process()), (Color(color), Va::new(0x1000), Va::new(0x1002), Va::new(0x1004)));
            prop_assert_eq!(answer, Ok(Answer::new(0)));
            let Hls { hue, luminance, saturation } = rgb_to_hls(color);
            let written: Vec<u8> = memory.values().copied().collect();
            prop_assert_eq!(written, [hue, luminance, saturation].map(u16::to_le_bytes).concat());
        }

        #[test]
        fn only_the_low_words_are_taken(hue: u16, luminance: u16, saturation: u16, above: u16) {
            let level = |word: u16| Level(u32::from(word) | u32::from(above) << 16);
            let answer = color_hls_to_rgb((), (level(hue), level(luminance), level(saturation)));
            prop_assert_eq!(answer, Ok(Answer::new(hls_to_rgb(Hls { hue, luminance, saturation }))));
        }

        #[test]
        fn a_nonzero_flag_scales(color: u32, amount in -1000..1000i32, flag: u32) {
            let answer = color_adjust_luma((), (Color(color), Amount(amount), Flag(flag)));
            prop_assert_eq!(answer, Ok(Answer::new(adjust_luma(color, Change { amount, scaled: flag != 0 }))));
        }
    }
}
