use proptest::prelude::*;

use sake_raster::geom::Rect;
use super::{Clipping, extent, rounded, through};

#[test]
fn halves_round_to_the_odd_side() {
    // guest/d3d6part.golden の round の点と、その矩形の左の端 + 2。
    for (value, expected) in [(10.5, 11), (5.5, 5), (9.5, 9), (8.5, 9), (7.5, 7), (11.5, 11), (4.5, 5), (12.5, 13), (6.5, 7), (10.75, 11), (10.25, 10), (3.46875, 3), (-16.0, -16)] {
        assert_eq!(rounded(value), expected, "{value}");
    }
}

#[test]
fn the_extent_grows_the_joined_box_and_keeps_it_in_the_view() {
    let view = Rect { left: 0, top: 0, right: 16, bottom: 16 };
    let empty = [100, 100, -100, -100];
    assert_eq!(extent(empty, &[[8.0, 8.0]], view), [6, 6, 10, 10]);
    assert_eq!(extent([5, 5, 6, 6], &[[8.0, 8.0]], view), [3, 3, 10, 10]);
    assert_eq!(extent(empty, &[[32.0, 8.0]], view), [30, 6, 16, 10]);
    assert_eq!(extent(empty, &[], view), [98, 98, -98, -98]);
}

#[test]
fn flags_pick_the_clipping() {
    assert_eq!(Clipping::of_flags(0), None);
    assert_eq!(Clipping::of_flags(1), Some(Clipping::Clipped));
    assert_eq!(Clipping::of_flags(3), Some(Clipping::Unclipped));
    assert_eq!(Clipping::of_flags(5), Some(Clipping::Clipped));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn rounding_stays_within_half(value in -10000.0f32..10000.0) {
        let out = f64::from(rounded(value));
        prop_assert!((out - f64::from(value)).abs() <= 0.5);
    }

    #[test]
    fn a_unit_matrix_keeps_the_point(point in prop::array::uniform3(-1000.0f32..1000.0)) {
        let mut unit = [0.0f32; 16];
        for at in [0, 5, 10, 15] {
            unit[at] = 1.0;
        }
        let [x, y, z, w] = through(point, &unit);
        prop_assert_eq!([x, y, z].map(f32::to_bits), point.map(f32::to_bits));
        prop_assert_eq!(w.to_bits(), 1.0f32.to_bits());
    }

    #[test]
    fn the_extent_never_leaves_the_view_on_the_near_side(before in prop::array::uniform4(-200i32..200), points in prop::collection::vec(prop::array::uniform2(-100.0f32..100.0), 0..8)) {
        let [x1, y1, x2, y2] = extent(before, &points, Rect { left: 2, top: 3, right: 14, bottom: 11 });
        prop_assert!(x1 >= 2 && y1 >= 3 && x2 <= 14 && y2 <= 11);
    }

    /// 切り取りは下の二つの旗だけで決まり、切り取らない旗が勝つ。
    #[test]
    fn the_unclipped_flag_wins(flags: u32) {
        prop_assert_eq!(Clipping::of_flags(flags), Clipping::of_flags(flags & 3));
        prop_assert_eq!(Clipping::of_flags(flags | 2), Some(Clipping::Unclipped));
        prop_assert_eq!(Clipping::of_flags(flags & !2).is_some(), flags & 1 != 0);
    }
}

use crate::transformed::{Codes, Depth, depth_of};

proptest::proptest! {
    #[test]
    fn codes_gather_every_vertex(words in proptest::collection::vec(proptest::prelude::any::<u32>(), 1..8)) {
        let gathered = words.iter().fold(Codes::NONE, |seen, &codes| seen.with(codes));
        proptest::prop_assert!(words.iter().all(|&codes| gathered.all & !codes == 0 && codes & !gathered.any == 0));
        proptest::prop_assert_eq!(gathered.all & !gathered.any, 0);
    }

    #[test]
    fn depth_divides_by_w(z in -1.0e6f32..1.0e6, w in proptest::prelude::any::<f32>()) {
        let found = depth_of([0.0, 0.0, z, w]);
        proptest::prop_assert_eq!(found.is_some(), w.is_finite() && w != 0.0);
        if let Some(Depth { rhw, z: deep }) = found {
            proptest::prop_assert_eq!((rhw.to_bits(), deep.to_bits()), ((1.0 / w).to_bits(), (z * (1.0 / w)).to_bits()));
        }
    }
}
