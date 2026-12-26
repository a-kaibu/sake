use super::{Advances, Design, Lengths, Letter, POINTS_PER_PIXEL, Room, Side, clipped, pixel, sampled, tail};
use crate::font::cells::Cells;
use crate::text::measure::Ruler;
use crate::text::spread::Cell;
use proptest::prelude::*;
use sake_vector::real::Real;

fn letter() -> impl Strategy<Value = Letter> {
    (1_i32..100, 0_i64..64, 0_i64..64).prop_map(|(step, edge, near)| Letter { step, edge, near })
}

proptest! {
    #[test]
    fn the_pixel_is_within_half(value in -1.0e6_f32..1.0e6) {
        let value = Real::from_bits(value.to_bits());
        let at = Real::from_int(i32::try_from(pixel(value)).unwrap_or_default());
        prop_assert!(!Real::HALF.below((at - value).abs()));
    }

    #[test]
    fn the_sampled_spill_is_within_a_twelfth(past in -100_000_i64..100_000) {
        let counted = sampled(past).map(|near| near * Real::from_int(64));
        let exact = Real::from_int(i32::try_from(past).unwrap_or_default());
        prop_assert!(counted.is_some_and(|counted| (counted - exact).abs().below(Real::from_int(6))));
    }

    #[test]
    fn the_tail_is_what_the_last_step_leaves(step in 1_i32..100, edge in 0_i64..6400) {
        let one = Letter { step, edge, near: 0 };
        prop_assert_eq!(tail([one]), i64::from(step).saturating_mul(POINTS_PER_PIXEL).saturating_sub(edge));
        prop_assert_eq!(tail(Vec::new()), 0);
    }

    #[test]
    fn an_outer_letter_with_room_does_not_overhang(letters in proptest::collection::vec(letter(), 0..8), ppem in 8_u32..100) {
        let design = Design { upm: 2048, scale: 0x1000, ppem };
        let roomy: Vec<Letter> = letters.iter().map(|one| Letter { step: one.step.saturating_add(1), edge: one.edge, near: one.near }).collect();
        prop_assert!(design.reach(Side::Left, roomy.clone()) >= 0);
        prop_assert!(design.reach(Side::Right, roomy) >= 0);
    }

    #[test]
    fn without_a_tail_the_room_is_the_rounded_width(width in 1.0_f32..2000.0, ppem in 8_u32..100) {
        let width = Real::from_bits(width.to_bits());
        let room = Room { ppem, em: Real::from_int(16) }.of(width, 0);
        prop_assert!(room.is_some_and(|room| room >= pixel(width).saturating_sub(1) && room <= pixel(width).saturating_add(1)));
    }

    #[test]
    fn strung_places_follow_the_widths(widths in proptest::collection::vec(0_i64..200, 1..8), origin in -100_i32..100) {
        let ruler = Ruler { size: Real::from_int(16), cells: Cells { em: 16, ascent: 12, descent: 4, line: 16 }, typographic: true };
        let cells: Vec<Cell> = widths.iter().map(|width| Cell { nominal: *width, untracked: *width, step: 1, blank: false }).collect();
        let lengths = Lengths { ruler: &ruler, dots: Real::ONE };
        prop_assert_eq!(lengths.pixels(3), Some(Real::from_int(3)));
        let row = Advances { cells: &cells, widths: &widths, origin: Real::from_int(origin), parts: 4 };
        let strung = row.strung(lengths);
        let mut at = i64::from(origin).saturating_mul(4);
        let mut places = Vec::new();
        for width in &widths {
            places.push(at);
            at = at.saturating_add(width.saturating_mul(4));
        }
        prop_assert_eq!(strung.map(|strung| strung.places), Some(places));
    }

    #[test]
    fn only_positive_sides_clip(left in -100_i32..100, top in -100_i32..100, width in -100_i32..100, height in -100_i32..100) {
        let [across, down] = clipped([left, top, width, height].map(Real::from_int));
        prop_assert_eq!(across.is_some(), width > 0);
        prop_assert_eq!(down.is_some(), height > 0);
        prop_assert!(across.is_none_or(|(from, to)| from <= to));
    }
}
