use super::{Blend, Lay, Mixer, Tones, lay_row};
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
        let laid = lay_row(&mut mixer, &mut row, Lay { format: PixelFormat::Argb32, count, colors: &colors, first: 0 });
        prop_assert_eq!(laid, Some(()));
        let past = usize::try_from(count.wrapping_mul(4)).unwrap_or(usize::MAX);
        prop_assert_eq!(row.get(past..), before.get(past..));
    }
}
