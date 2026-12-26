//! 輪郭を点の並びにする性質。

use proptest::prelude::*;

use super::polygon;
use crate::figure::{Contour, Piece};
use crate::real::Real;

proptest! {
    #[test]
    fn a_polygon_of_lines_is_its_points(ends in prop::collection::vec((-64..64_i32, -64..64_i32), 0..8)) {
        let at = |(x, y)| [Real::from_int(x), Real::from_int(y)];
        let points: Vec<_> = ends.into_iter().map(at).collect();
        let pieces = points.iter().copied().map(Piece::Line).collect();
        let contour = Contour { start: [Real::ZERO; 2], pieces, marks: Vec::new(), closed: true, filled: true };
        let found = polygon(&contour);
        prop_assert_eq!(found.first(), Some(&[Real::ZERO; 2]));
        prop_assert_eq!(found.get(1..), Some(&points[..]));
    }
}
