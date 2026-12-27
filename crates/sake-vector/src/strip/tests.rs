//! 輪郭を点の並びにする性質。

use proptest::prelude::*;

use super::{kept_within, polygon};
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

proptest! {
    /// 切った輪郭の線の端は、中身の範囲の中にある (割り算の丸めの分を除く)。
    #[test]
    fn a_cut_outline_stays_in_the_content(ends in prop::collection::vec((-64..64_i32, -64..64_i32), 1..8), curve in prop::array::uniform6(-64..64_i32), curved in any::<bool>()) {
        let at = |x, y| [Real::from_int(x), Real::from_int(y)];
        let mut pieces: Vec<Piece> = ends.into_iter().map(|(x, y)| Piece::Line(at(x, y))).collect();
        if curved {
            let [a, b, c, d, e, f] = curve;
            pieces.push(Piece::Curve([at(a, b), at(c, d), at(e, f)]));
        }
        let contour = Contour { start: [Real::ZERO; 2], pieces, marks: Vec::new(), closed: true, filled: true };
        let [low, high] = [-20, 30].map(Real::from_int);
        let [least, most] = [-20.01, 30.01].map(Real::of);
        for kept in kept_within(vec![contour], [low, low, high, high], curved) {
            let ends = core::iter::once(kept.start).chain(kept.pieces.iter().flat_map(|piece| match piece {
                Piece::Line(to) => vec![*to],
                Piece::Curve(points) => points.to_vec(),
            }));
            for at in ends.flatten() {
                prop_assert!(least.at_most(at) && at.at_most(most));
            }
        }
    }
}
