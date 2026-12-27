use proptest::prelude::*;

use super::convert::{Alpha, Color, Way, joined, narrowed, narrowed_alpha, premultiplied, turned, widened, widened_alpha, words};
use super::format::PixelFormat;
use super::palette::{Chooser, Palette};

/// 不透明とみなした、上の 4 ビットに切った色と、パレットの色の距離を、広い整数で数える。
fn far(color: Color, entry: u32) -> u64 {
    let [blue, green, red, _] = color.map(|value| (value & 0xf0) | (value >> 4));
    [blue, green, red, u8::MAX].iter().zip(entry.to_le_bytes()).map(|(&mine, theirs)| u64::from(mine.abs_diff(theirs)).pow(2)).sum()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_known_code_reads_back(code in prop_oneof![any::<u32>(), prop::sample::select(vec![0, 0x0003_0101, 0x0002_1808, 0x0026_200a, 0x001c_400e])]) {
        prop_assert!(PixelFormat::of(code).is_none_or(|format| format.code() == code));
    }

    #[test]
    fn premultiplying_never_raises_a_channel(value in any::<u8>(), alpha in any::<u8>()) {
        let kept = premultiplied(value, Alpha(alpha));
        prop_assert!(kept <= value && kept <= alpha);
    }

    #[test]
    fn widening_then_narrowing_keeps_a_channel(value in any::<u8>()) {
        prop_assert_eq!(narrowed(widened(value)), value);
        // 透明度は両向きとも切り捨てるので、戻すと一つ下がることがある。
        let back = narrowed_alpha(widened_alpha(value));
        prop_assert!(back == value || back.checked_add(1) == Some(value));
    }

    #[test]
    fn four_words_read_back(value in any::<u64>()) {
        prop_assert_eq!(joined(words(value)), value);
    }

    #[test]
    fn reading_in_the_same_format_keeps_the_value(value in any::<u64>(), format in prop::sample::select(vec![PixelFormat::Index8, PixelFormat::Rgb24, PixelFormat::Argb32, PixelFormat::Cmyk32])) {
        prop_assert_eq!(turned(Way::Read, (format, &Palette::default()), format, value, |_| None), Some(value));
    }

    #[test]
    fn the_nearest_color_is_the_first_of_the_closest(colors in prop::collection::vec(any::<u32>(), 1..=256), color in any::<Color>()) {
        let palette = Palette { flags: 0, colors };
        let slow = palette.colors.iter().enumerate().min_by_key(|(_, entry)| far(color, **entry)).and_then(|(index, _)| u8::try_from(index).ok());
        prop_assert_eq!(palette.nearest(PixelFormat::Index8, color), slow);
    }

    #[test]
    fn remembered_colors_answer_as_the_palette(colors in prop::collection::vec(any::<u32>(), 1..=20), asked in prop::collection::vec(any::<Color>(), 1..40)) {
        let palette = Palette { flags: 0, colors };
        let mut chooser = Chooser::new(&palette, PixelFormat::Index8);
        for color in asked {
            prop_assert_eq!(chooser.nearest(color), palette.nearest(PixelFormat::Index8, color));
        }
    }
}
