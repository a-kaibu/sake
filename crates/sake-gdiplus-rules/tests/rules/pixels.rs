//! 画素の値と、画素の重ね方と、伸び縮み。

use proptest::prelude::*;
use sake_gdiplus_rules::paint::mix::{Compose, Mixer, recast};
use sake_gdiplus_rules::paint::sample::{Laid, Span, Taken};
use sake_gdiplus_rules::pixel::convert::{color_of, value_of};
use sake_gdiplus_rules::pixel::format::PixelFormat;
use sake_gdiplus_rules::pixel::palette::Palette;
use sake_vector::real::Real;

proptest! {
    #[test]
    fn a_lent_format_has_a_color_or_is_gray(format in prop::sample::select(PixelFormat::ALL.to_vec()), value: u64) {
        let known = color_of(format, value, &Palette::of(format)).is_some();
        prop_assert_eq!(format.lends(), known || format == PixelFormat::Gray16);
        prop_assert_eq!(value_of(format, [0; 4], |_| Some(0)).is_some(), known);
    }

    #[test]
    fn a_packed_value_reads_back(
        (format, held) in prop::sample::select(vec![
            (PixelFormat::Rgb555, 0x7fff_u64), (PixelFormat::Rgb565, 0xffff), (PixelFormat::Argb1555, 0xffff), (PixelFormat::Rgb24, 0xff_ffff), (PixelFormat::Argb32, 0xffff_ffff),
        ]),
        value: u32,
    ) {
        let value = u64::from(value) & held;
        let color = color_of(format, value, &Palette::default());
        prop_assert_eq!(color.and_then(|color| value_of(format, color, |_| None)), Some(value));
    }

    #[test]
    fn an_indexed_value_is_the_chosen_number(color: [u8; 4], chosen in 0_u8..16) {
        let palette = Palette::of(PixelFormat::Index4);
        prop_assert_eq!(value_of(PixelFormat::Index4, color, |_| Some(chosen)), Some(u64::from(chosen)));
        prop_assert_eq!(color_of(PixelFormat::Index4, u64::from(chosen), &palette), Some(palette.color(chosen)));
    }

    #[test]
    fn an_opaque_color_survives_a_recast(color in 0_u32..0x0100_0000) {
        let opaque = u64::from(color | 0xff00_0000);
        prop_assert_eq!(recast(PixelFormat::Argb32, PixelFormat::Pargb32, opaque), opaque);
        prop_assert_eq!(recast(PixelFormat::Pargb32, PixelFormat::Argb32, opaque), opaque);
        prop_assert_eq!(recast(PixelFormat::Argb32, PixelFormat::Rgb24, opaque), u64::from(color));
        prop_assert_eq!(recast(PixelFormat::Argb32, PixelFormat::Cmyk32, opaque), opaque);
    }

    #[test]
    fn only_a_copying_mixer_forgets_what_is_under(source: u32, under: u32, copies: bool) {
        let palette = Palette::default();
        let compose = if copies { Compose::Copy } else { Compose::Over };
        let mut mixer = Mixer::new(PixelFormat::Pargb32, false, &palette).composing(compose);
        prop_assert_eq!(mixer.copies(), copies);
        let clear = source & 0x00ff_ffff;
        if !mixer.copies() {
            prop_assert_eq!(mixer.over(Some(clear), u64::from(under)), Some(u64::from(under)));
        }
    }

    #[test]
    fn an_unscaled_side_reads_its_own_pixels(source in 1_u32..200, dest in 1_u32..200, at in 0_u32..200, origin in -50_i32..50) {
        let laid = Laid { start: Real::from_int(0), length: Real::from_int(dest.cast_signed()) };
        let Some(span) = Span::new(laid, Taken { origin, length: source }) else { panic!("置けない") };
        let first = i64::from(origin);
        if span.copies() {
            prop_assert_eq!(span.nearest(at), (at < dest).then_some(first.saturating_add(i64::from(at))));
            prop_assert_eq!(span.nearest(at).is_some_and(|read| span.covers(read)), at < source);
        } else if source < dest {
            let last = dest.saturating_sub(1);
            prop_assert!(span.nearest(last).is_none_or(|read| read <= first.saturating_add(i64::from(last))));
        }
        prop_assert!(span.covers(first) && !span.covers(first.saturating_sub(1)) && !span.covers(first.saturating_add(i64::from(source))));
    }
}
