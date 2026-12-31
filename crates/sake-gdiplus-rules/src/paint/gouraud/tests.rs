use proptest::prelude::*;
use sake_vector::real::Real;

use super::Gouraud;
use crate::Point;
use crate::path_gradient::{CLAMP, Fresh, PathGradient};

proptest! {
    #[test]
    fn every_pixel_stays_within_its_alpha(half in 4i32..100, color in any::<u32>(), around in proptest::collection::vec(any::<u32>(), 4)) {
        let at = |x: i32, y: i32| Point { x: Real::from_int(x), y: Real::from_int(y) };
        let size = half.saturating_mul(2);
        let points = vec![at(0, 0), at(size, 0), at(size, size), at(0, size)];
        let brush = PathGradient::around(&points, Fresh { color, wrap: CLAMP }).map(|mut brush| {
            brush.surround = around;
            brush.outlined(points)
        });
        let Some(gouraud) = brush.as_ref().and_then(Gouraud::new) else { return Err(TestCaseError::fail("no brush")) };
        let width = u32::try_from(size).unwrap_or_default().saturating_add(8);
        let row = gouraud.row(u32::try_from(half).unwrap_or_default(), 0..width);
        prop_assert_eq!(row.len(), usize::try_from(width).unwrap_or_default());
        let premultiplied = row.iter().all(|pixel| {
            let [blue, green, red, alpha] = pixel.to_le_bytes();
            blue <= alpha && green <= alpha && red <= alpha
        });
        prop_assert!(premultiplied);
        prop_assert_eq!(row.last().copied(), Some(0));
    }
}
