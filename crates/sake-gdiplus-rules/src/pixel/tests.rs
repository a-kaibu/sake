use proptest::prelude::*;

use super::convert::{Alpha, Color, Way, joined, narrowed, narrowed_alpha, premultiplied, turned, widened, widened_alpha, words};
use super::format::PixelFormat;
use super::rotate::{Column, Turn, copy_pixel};
use sake_geom::{Point, Size};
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

proptest! {
    #[test]
    fn every_turn_moves_each_pixel_once(width in 1_u32..9, height in 1_u32..9, kind in 0_u32..10, bits in prop::sample::select(vec![1_u32, 4, 8, 16, 24, 32])) {
        let turn = Turn::of(kind);
        prop_assert_eq!(turn.is_some(), kind < 8);
        let Some(turn) = turn else { return Ok(()) };
        let size = Size { width, height };
        let turned = turn.size(size);
        prop_assert_eq!(turn.keeps(), kind == 0);
        prop_assert_eq!(turn.swaps(), kind % 2 == 1);
        prop_assert_eq!(turned != size, turn.swaps() && width != height);
        let mut seen = Vec::new();
        for y in 0..turned.height {
            for x in 0..turned.width {
                let from = turn.source(Point { x, y }, size);
                prop_assert!(from.is_some_and(|from| from.x < width && from.y < height));
                seen.extend(from.map(|from| (from.x, from.y)));
            }
        }
        seen.sort_unstable();
        seen.dedup();
        prop_assert_eq!(u64::try_from(seen.len()).ok(), Some(u64::from(width).saturating_mul(u64::from(height))));
        prop_assert_eq!(turn.source(Point { x: turned.width, y: 0 }, size), None);

        // 一画素の写しは、その画素だけを替える
        let row: Vec<u8> = (0..40_u8).map(|byte| byte.wrapping_mul(37).wrapping_add(11)).collect();
        let mut into = vec![0_u8; 40];
        let at = width.saturating_sub(1);
        prop_assert_eq!(copy_pixel(bits, Column { row: &row, x: at }, Column { row: &mut into, x: at }), Some(()));
        let first = usize::try_from(u64::from(at).saturating_mul(u64::from(bits)) / 8).unwrap_or_default();
        let length = usize::try_from(bits.max(8) / 8).unwrap_or_default();
        for (index, (&new, &old)) in into.iter().zip(&row).enumerate() {
            if index < first || index >= first.saturating_add(length) {
                prop_assert_eq!(new, 0);
            } else {
                prop_assert_eq!(new & !old, 0);
            }
        }
        prop_assert_eq!(copy_pixel(bits, Column { row: &row, x: 400 }, Column { row: &mut into, x: 0 }), None);
    }
}
