//! 線を太らせるペンの性質。

use proptest::prelude::*;

use super::{Cap, Pen, Stretch, Way};
use crate::matrix::IDENTITY;
use crate::real::{Double, Real};

/// 整数の向き。
fn way(x: i32, y: i32) -> Way {
    Way { x: Double::of(Real::from_int(x)), y: Double::of(Real::from_int(y)) }
}

proptest! {
    #[test]
    fn a_round_pen_aims_to_half_the_width(half in 1..64_i32, along in 1..64_i32) {
        let Ok(Some(pen)) = Pen::new(IDENTITY, Real::from_int(half.strict_mul(2))) else { return Err(TestCaseError::fail("no pen")) };
        let aim = pen.aim(way(along, 0));
        // 長さで割って掛けるので、末尾の一桁はずれる。
        let near = (aim.x - way(half, 0).x).abs().at_most(Double::exact(1e-9));
        prop_assert!(near && aim.y.equals(Double::ZERO));
        prop_assert_eq!(pen.ahead(aim), aim);
    }

    #[test]
    fn every_cap_ends_at_the_far_side(out in -64..64_i32, across in 1..64_i32) {
        let (from, to, centre, outward) = (way(0, across), way(0, across.strict_neg()), way(0, 0), way(out, 0));
        for cap in [Cap::Flat, Cap::Square, Cap::Triangle, Cap::Round] {
            let lines = cap.lines(centre, [from, to], outward);
            prop_assert_eq!(lines.last().map(Stretch::end), Some(to));
        }
    }
}
