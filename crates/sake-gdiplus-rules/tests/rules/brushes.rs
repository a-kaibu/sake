//! グラデーションの筆の混ぜ方と、線の形。

use proptest::prelude::*;
use sake_gdiplus_rules::blend::Blend;
use sake_gdiplus_rules::page::{Page, logfont_height};
use sake_gdiplus_rules::status::Status;
use sake_gdiplus_rules::stroke::Nib;
use sake_vector::real::Real;

use super::real;

/// 八分の一を単位にした数。
fn eighths(value: i32) -> Real {
    real(value) / real(8)
}

fn unit() -> impl Strategy<Value = Real> {
    (0_u32..=0x3f80_0000).prop_map(Real::from_bits)
}

/// 係数の並び。色の並びと一つだけの係数なら空。
fn factors(blend: Blend) -> Vec<(Real, Real)> {
    match blend {
        Blend::Factors(pairs) => pairs,
        Blend::One(_) | Blend::Colors(_) => Vec::new(),
    }
}

proptest! {
    #[test]
    fn factors_need_both_ends(pairs in prop::collection::vec((any::<u32>(), 0_i32..=8), 0..5)) {
        let given: Vec<(u32, Real)> = pairs.iter().map(|&(factor, place)| (factor, eighths(place))).collect();
        let wanted = match pairs.as_slice() {
            [(factor, _)] => Ok(Blend::One(Real::from_bits(*factor))),
            [(_, 0), .., (_, 8)] => Ok(Blend::Factors(given.iter().map(|&(factor, place)| (Real::from_bits(factor), place)).collect())),
            [] | [_, _, ..] => Err(Status::InvalidParameter),
        };
        prop_assert_eq!(Blend::of_factor_words(given), wanted);
    }

    #[test]
    fn a_shape_rises_to_its_height_at_the_focus(focus in -2_i32..=10, scale in -2_i32..=10) {
        let inside = (0..=8).contains(&focus) && (0..=8).contains(&scale);
        let (at, height) = (eighths(focus), eighths(scale));
        for shape in [Blend::triangle(at, height), Blend::sigma(at, height)] {
            prop_assert_eq!(shape.is_ok(), inside);
            let Ok(shape) = shape else { continue };
            let pairs = factors(shape);
            let ends = pairs.first().zip(pairs.last()).map(|(first, last)| (first.1, last.1));
            prop_assert_eq!(ends, Some((Real::ZERO, Real::ONE)));
            prop_assert!(pairs.iter().zip(pairs.iter().skip(1)).all(|(before, after)| before.1.below(after.1)));
            prop_assert!(pairs.iter().all(|(factor, _)| Real::ZERO.at_most(*factor) && factor.at_most(height)));
            prop_assert!(pairs.iter().any(|(factor, place)| place.equals(at) && factor.equals(height)));
        }
    }

    #[test]
    fn mirroring_drops_the_fine_digits_once(pairs in prop::collection::vec((unit(), unit(), any::<u32>()), 0..5)) {
        let blend = Blend::Factors(pairs.iter().map(|&(factor, place, _)| (factor, place)).collect());
        let once = blend.clone().through_mirror();
        prop_assert_eq!(once.clone().through_mirror(), once.clone());
        let slip = Real::from_bits(0x3380_0000);
        for ((factor, place), (kept, at)) in factors(blend).into_iter().zip(factors(once)) {
            prop_assert!((kept - factor).abs().at_most(slip) && (at - place).abs().at_most(slip));
        }
        let colored = Blend::Colors(pairs.iter().map(|&(_, place, color)| (color, place)).collect()).through_mirror();
        let kept: Vec<u32> = colored.colors().into_iter().flatten().map(|&(color, _)| color).collect();
        prop_assert_eq!(kept, pairs.iter().map(|&(_, _, color)| color).collect::<Vec<_>>());
    }

    #[test]
    fn a_nib_grows_only_in_world_units(thickness in 0_i32..64, width in 0_i32..64, scales: bool, by in 1_i32..8) {
        let nib = Nib { thickness: real(thickness), width: real(width), scales, opaque: true, widens: true };
        let grown = nib.magnified(real(by));
        let times = if scales { by } else { 1 };
        prop_assert_eq!((grown.thickness, grown.width), (real(thickness.saturating_mul(times)), real(width.saturating_mul(times))));
        prop_assert_eq!((grown.scales, grown.opaque, grown.widens), (scales, true, true));
    }

    #[test]
    fn the_accepted_scales_are_one_positive_span(mut scales in prop::array::uniform3((0_u32..=0x7f80_0000).prop_map(Real::from_bits)), nan in 0x7f80_0001_u32..=0x7fff_ffff) {
        scales.sort_by_key(|scale| scale.bits());
        let [least, middle, most] = scales;
        if Page::accepts(least) && Page::accepts(most) {
            prop_assert!(Page::accepts(middle));
        }
        if least.is_finite() {
            prop_assert!(!Page::accepts(least.minus()));
        }
        prop_assert!(Page::accepts(Real::from_bits(nan)));
        prop_assert!(Page::accepts(Real::ONE) && !Page::accepts(Real::from_bits(0x7f80_0000)));
    }

    #[test]
    fn a_font_height_is_the_negative_nearest_pixel(em in 0_i32..100_000, slip in -3_i32..=3) {
        prop_assert_eq!(logfont_height(real(em) + eighths(slip)).cast_signed(), em.wrapping_neg());
    }
}
