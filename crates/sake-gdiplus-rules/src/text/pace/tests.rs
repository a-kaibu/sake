use super::{Paced, Parts, Scaled, Sides, Slid, Steps, Walk, slid};
use crate::text::measure::{GRID, whole};
use crate::text::spread::Scale;
use proptest::prelude::*;
use sake_vector::real::Real;

proptest! {
    #[test]
    fn whole_lengths_are_counted_in_their_steps(value in -1000i32..1000, per in 1i32..64) {
        let steps = Steps { per: Real::from_int(per) }.of(Real::from_int(value));
        prop_assert_eq!(steps, i64::from(value.wrapping_mul(per)));
    }

    #[test]
    fn splitting_a_place_gives_it_back(place in -1_000_000i64..1_000_000, parts in 1i64..16) {
        let split = Parts(parts).split(place);
        prop_assert!((0..parts).contains(&split.part));
        prop_assert_eq!(split.pixel.wrapping_mul(parts).wrapping_add(split.part), place);
        prop_assert!(Parts(parts).length(split.pixel.wrapping_mul(parts)).is_some_and(|length| i64::from(whole(length)) == split.pixel));
    }

    #[test]
    fn hinting_is_the_em_or_one_step_below(size in 1.0f32..200.0, dots in 0.5f32..4.0) {
        let scaled = Scaled { size: Real::from_bits(size.to_bits()), dots: Real::from_bits(dots.to_bits()) };
        let (em, hinted) = (scaled.em(), scaled.hinted());
        prop_assert!(whole(hinted) == whole(em) || whole(hinted).wrapping_add(1) == whole(em));
    }

    #[test]
    fn a_side_without_margins_keeps_only_the_reach(em in 8i32..300, reach in -4096i64..4096) {
        let bare = Paced { em: Real::from_int(em), typographic: true };
        prop_assert!(bare.margin().equals(Real::ZERO));
        prop_assert_eq!(bare.margin_pixels(), 0);
        prop_assert_eq!(bare.room(reach), reach / 16);
        prop_assert_eq!(bare.beyond(reach), Some(reach < 0));
        let margined = Paced { typographic: false, ..bare };
        prop_assert!(margined.room(reach) >= bare.room(reach));
        prop_assert_eq!(margined.margin_pixels(), i64::from(em / 6));
    }

    #[test]
    fn the_scale_is_the_em_in_sixteen_bit_fractions(em in 1i32..512, units in prop::sample::select(vec![256u16, 512, 1024, 2048])) {
        let scale = Paced { em: Real::from_int(em), typographic: true }.scale(units);
        prop_assert_eq!(Some(scale), i64::from(em).wrapping_mul(0x1_0000).checked_div(i64::from(units)));
    }

    #[test]
    fn a_grid_length_of_the_whole_em_is_the_em(em in 1i32..1000) {
        let length = Paced { em: Real::from_int(em), typographic: true }.length(i64::from(whole(GRID)));
        prop_assert!(length.is_some_and(|length| length.equals(Real::from_int(em))));
    }

    #[test]
    fn a_line_takes_in_what_its_side_has_room_for(left in -100i64..100, right in -100i64..100, absorbed in -1000i32..1000) {
        let sides = Sides { left, right };
        prop_assert_eq!(sides.limit(0), right);
        prop_assert_eq!(sides.limit(2), left);
        prop_assert_eq!(sides.limit(1), left.min(right).wrapping_mul(2));
        prop_assert!(slid(absorbed, 0).equals(Real::ZERO));
        prop_assert!(slid(absorbed, 2).equals(Real::from_int(absorbed)));
        prop_assert!(slid(absorbed, 1).equals(Real::from_int(absorbed) / Real::from_int(2)));
    }

    #[test]
    fn walked_letters_advance_and_rule_only_their_count(widths in prop::collection::vec(0i64..4096, 0..16), pixel in -100i64..100, ruled in 0usize..20) {
        let walked = Walk { pixel, parts: 4, ruled }.walk(Scale { em: Real::from_int(24) }, &widths);
        let kept = walked.is_some_and(|walked| {
            walked.places.len() == widths.len()
                && walked.places.windows(2).all(|pair| pair.first() <= pair.last())
                && walked.places.first().is_none_or(|first| *first == pixel.wrapping_mul(4))
                && walked.ruled == widths.iter().take(ruled).sum::<i64>()
        });
        prop_assert!(kept);
    }
}

proptest! {
    #[test]
    fn padding_adds_the_margin_on_one_side(em in 1i32..2000, room in -100_000i64..100_000, typographic: bool) {
        let paced = Paced { em: Real::from_int(em), typographic };
        prop_assert_eq!(paced.padded(room), room.saturating_add(paced.margin_pixels()));
    }

    #[test]
    fn a_slid_start_moves_by_the_length(start in -100_000i32..100_000, by in -100_000i32..100_000) {
        let place = Slid { start: Real::from_int(start), by: Real::from_int(by) }.place();
        prop_assert_eq!(place.bits(), Real::from_int(start.saturating_add(by)).bits());
    }
}
