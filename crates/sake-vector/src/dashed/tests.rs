//! 点線の輪郭の性質。

use proptest::prelude::*;

use super::{Dashes, coursed, dashed};
use crate::chord::Course;
use crate::figure::Outline;
use crate::matrix::{IDENTITY, Matrix};
use crate::real::Real;
use crate::widen::Look;

fn scaled(across: i32, down: i32) -> Matrix {
    [Real::from_int(across), Real::ZERO, Real::ZERO, Real::from_int(down), Real::ZERO, Real::ZERO]
}

proptest! {
    #[test]
    fn a_rectangle_stretched_without_turning_stays_one(width in 1..40_i32, height in 1..40_i32, across in 1..5_i32, down in 1..5_i32) {
        let outline = Outline::rectangle([0, 0, width, height].map(Real::from_int));
        let (placed, course) = coursed(&outline, &[scaled(across, down)]);
        prop_assert_eq!(course, Course::Rectangle);
        let far = [width.saturating_mul(across), height.saturating_mul(down)].map(Real::from_int);
        prop_assert_eq!(placed, Outline::rectangle([Real::ZERO, Real::ZERO, far[0], far[1]]));
    }

    #[test]
    fn dashes_give_finite_outlines(width in 1..40_i32, height in 1..40_i32, dash in 1..6_i32, gap in 1..6_i32) {
        let outline = Outline::rectangle([0, 0, width, height].map(Real::from_int));
        let dashes = Dashes { lengths: [dash, gap].map(Real::from_int).to_vec(), offset: Real::ZERO };
        let made = dashed((&outline, Course::Rectangle), IDENTITY, Real::ONE, (Look::PLAIN, &dashes));
        let made = made.map_err(|_| TestCaseError::fail("refused"))?;
        prop_assert!(!made.is_empty());
        for contour in made {
            prop_assert!(contour.start.iter().all(|value| value.is_finite()));
        }
    }
}
