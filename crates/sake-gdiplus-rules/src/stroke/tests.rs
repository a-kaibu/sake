//! 一本の線の形の性質。

use proptest::prelude::*;
use sake_geom::Size;
use sake_vector::real::Real;

use super::{Nib, reached, stroke};
use crate::Point;
use crate::paint::area::Reach;
use crate::paint::cover::Cover;

fn point((x, y): (i32, i32)) -> Point {
    Point { x: Real::from_int(x), y: Real::from_int(y) }
}

const HAIR: Nib = Nib { thickness: Real::ONE, width: Real::ONE, scales: false, opaque: true, widens: true };

proptest! {
    #[test]
    fn a_line_without_length_paints_nothing(at in (-500i32..500, -500i32..500), thickness in 0i32..20, smoothing in 0u32..6) {
        let thick = Real::from_int(thickness);
        let nib = Nib { thickness: thick, width: thick, ..HAIR };
        prop_assert_eq!(stroke([point(at), point(at)], nib, (Real::ONE, smoothing), Size { width: 64, height: 64 }), Reach::Outside);
    }

    #[test]
    fn a_line_past_the_picture_paints_nothing(from in (100i32..500, 100i32..500), to in (100i32..500, 100i32..500), smoothing in 0u32..6) {
        prop_assert_eq!(stroke([point(from), point(to)], HAIR, (Real::ONE, smoothing), Size { width: 64, height: 64 }), Reach::Outside);
    }

    #[test]
    fn a_rough_opaque_hair_is_traced(from in (0i32..64, 0i32..64), to in (0i32..64, 0i32..64)) {
        prop_assume!(from != to);
        let reach = stroke([point(from), point(to)], HAIR, (Real::ONE, crate::paint::area::ROUGH), Size { width: 64, height: 64 });
        prop_assert!(matches!(reach, Reach::Touches(Some(Cover::Trace(_)))), "{reach:?}");
    }

    #[test]
    fn the_reached_block_holds_both_ends(from in (-500i32..500, -500i32..500), to in (-500i32..500, -500i32..500)) {
        let block = reached([point(from), point(to)], HAIR, Real::ONE);
        for (x, y) in [from, to] {
            prop_assert!(block.left < x && x < block.right && block.top < y && y < block.bottom, "{block:?}");
        }
    }
}
