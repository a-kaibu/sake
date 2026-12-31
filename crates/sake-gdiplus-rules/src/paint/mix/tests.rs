use super::{Blend, Compose, Lay, Mixer, Tones, lay_row, replace_row};
use crate::pixel::format::PixelFormat;
use crate::pixel::palette::Palette;
use proptest::prelude::*;

/// 色の値をそのまま光の強さとする表。
fn identity() -> [u8; 256] {
    let mut table = [0; 256];
    for (value, entry) in (0..=u8::MAX).zip(table.iter_mut()) {
        *entry = value;
    }
    table
}

proptest! {
    #[test]
    fn no_level_keeps_what_is_under(ink in any::<u8>(), under in any::<u8>(), alpha in any::<u8>()) {
        let table = identity();
        let tones = Tones { linear: &table, curved: &table, alpha };
        prop_assert_eq!(tones.blended(Blend { ink, under, level: 0 }), under);
    }

    #[test]
    fn a_blend_lies_between_and_a_whole_opaque_one_is_the_ink(ink in any::<u8>(), under in any::<u8>(), level in 1u8..=6, alpha in any::<u8>()) {
        let table = identity();
        let mixed = Tones { linear: &table, curved: &table, alpha }.blended(Blend { ink, under, level });
        prop_assert!((ink.min(under)..=ink.max(under)).contains(&mixed));
        let whole = Tones { linear: &table, curved: &table, alpha: u8::MAX }.blended(Blend { ink, under, level: 6 });
        prop_assert_eq!(whole, ink);
    }

    #[test]
    fn laying_keeps_what_lies_past_the_count(mut row in prop::collection::vec(any::<u8>(), 16..32), count in 0u32..4, color in any::<u32>()) {
        let before = row.clone();
        let palette = Palette::default();
        let mut mixer = Mixer::new(PixelFormat::Argb32, false, &palette);
        let colors = [color];
        let laid = lay_row(&mut mixer, &mut row, Lay { format: PixelFormat::Argb32, count, colors: &colors, first: 0, counts: &[] });
        prop_assert_eq!(laid, Some(()));
        let past = usize::try_from(count.wrapping_mul(4)).unwrap_or(usize::MAX);
        prop_assert_eq!(row.get(past..), before.get(past..));
    }
}

proptest! {
    #[test]
    fn a_pixel_without_coverage_is_left_as_it_was(under in any::<[u32; 4]>(), colors in any::<[u32; 4]>()) {
        let palette = Palette::default();
        let mut mixer = Mixer::new(PixelFormat::Argb32, false, &palette);
        let mut row: Vec<u8> = under.iter().flat_map(|value| value.to_le_bytes()).collect();
        let laid = lay_row(&mut mixer, &mut row, Lay { format: PixelFormat::Argb32, count: 4, colors: &colors, first: 0, counts: &[0; 4] });
        prop_assert_eq!(laid, Some(()));
        let kept: Vec<u8> = under.iter().flat_map(|value| value.to_le_bytes()).collect();
        prop_assert_eq!(row, kept);
    }

    #[test]
    fn replacing_keeps_what_is_not_painted(under in any::<[u32; 4]>(), colors in any::<[u32; 4]>(), counts in [0u32..3, 0u32..3, 0u32..3, 0u32..3], mode in any::<u32>()) {
        let palette = Palette::default();
        let mut mixer = Mixer::new(PixelFormat::Pargb32, false, &palette).composing(Compose::Copy);
        let mut row: Vec<u8> = under.iter().flat_map(|value| value.to_le_bytes()).collect();
        let laid = replace_row(&mut mixer, &mut row, Lay { format: PixelFormat::Pargb32, count: 4, colors: &colors, first: 0, counts: &counts });
        prop_assert_eq!(laid, Some(()));
        let (cells, _) = row.as_chunks::<4>();
        for (((cell, under), color), count) in cells.iter().zip(under).zip(colors).zip(counts) {
            let painted = if color >> 24 == 0 { 0 } else { color };
            prop_assert_eq!(u32::from_le_bytes(*cell), if count > 0 { painted } else { under });
        }
        prop_assert_eq!(Compose::of(mode) == Compose::Copy, mode == 1);
    }
}
