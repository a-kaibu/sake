use proptest::prelude::*;

use super::*;

fn point(x: i32, y: i32) -> Point {
    Point { x: Real::from_int(x), y: Real::from_int(y) }
}

proptest! {
    /// 長方形の 3 点は、始まりと大きさになる。
    #[test]
    fn a_rectangle_is_upright(x in -100i32..100, y in -100i32..100, width in -100i32..100, height in -100i32..100) {
        let corners = Corners::of([point(x, y), point(x.saturating_add(width), y), point(x, y.saturating_add(height))]);
        let Corners::Upright(rect) = corners else { panic!("長方形") };
        prop_assert!(rect.iter().zip([x, y, width, height]).all(|(got, want)| got.equals(Real::from_int(want))));
    }

    /// 長さの隅は 3 点に写る。大きさが 2 の冪なら誤差なく一致する。
    #[test]
    fn the_corners_of_the_extent_land_on_the_points(start in (-100i32..100, -100i32..100), along in (-100i32..100, -100i32..100), down in (-100i32..100, -100i32..100), wide in 0u32..6, tall in 0u32..6) {
        let points = [start, along, down].map(|(x, y)| point(x, y));
        let slant = Slant { start: points[0], along: points[1], down: points[2] };
        let (wide, tall) = (Real::from_int(1 << wide), Real::from_int(1 << tall));
        let onto = slant.onto([wide, tall]);
        for (from, to) in [(Point { x: Real::ZERO, y: Real::ZERO }, points[0]), (Point { x: wide, y: Real::ZERO }, points[1]), (Point { x: Real::ZERO, y: tall }, points[2])] {
            let got = onto.point(from);
            prop_assert!(got.x.equals(to.x) && got.y.equals(to.y));
        }
    }
}
