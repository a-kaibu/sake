use super::{Hatching, Picture, Samples, Stretch, Tiling, covering, mesh, mesh_level, whole_shift};
use crate::matrix::Matrix;
use crate::warp::Warp;
use core::convert::Infallible;
use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_vector::real::Real;

fn tiling() -> impl Strategy<Value = Tiling> {
    (any::<bool>(), any::<bool>()).prop_map(|(folded, once)| Tiling { folded, once })
}

proptest! {
    #[test]
    fn covering_never_exceeds_the_alpha(color in any::<u32>()) {
        let [blue, green, red, alpha] = covering(color).to_le_bytes();
        prop_assert!(blue <= alpha && green <= alpha && red <= alpha);
        prop_assert_eq!(alpha, color.to_le_bytes()[3]);
    }

    #[test]
    fn sharing_grows_with_the_count(color in any::<u32>(), count in 0_u32..64) {
        let part = |count| Samples { count, full: 64 }.share(color).to_le_bytes();
        prop_assert!(part(count).iter().zip(part(count.saturating_add(1))).all(|(less, more)| *less <= more));
        prop_assert_eq!(part(64), color.to_le_bytes());
        prop_assert_eq!(part(0), [0; 4]);
    }

    #[test]
    fn shades_run_from_back_to_fore(fore in any::<u32>(), back in any::<u32>(), gamma in any::<bool>()) {
        let [first, second, third, last] = Hatching { fore, back }.shades(gamma);
        prop_assert_eq!([first, last], [covering(back), covering(fore)]);
        for middle in [second, third] {
            let between = middle.to_le_bytes().iter().zip(first.to_le_bytes()).zip(last.to_le_bytes()).all(|((value, low), high)| (low.min(high)..=low.max(high)).contains(value));
            prop_assert!(between);
        }
    }

    #[test]
    fn tiles_repeat_every_eight_pixels(style in 0_u32..53, x in 0_u32..1000, y in 0_u32..1000, left in any::<u32>(), top in any::<u32>()) {
        let (rows, origin) = (mesh(style), Point { x: left, y: top });
        let here = mesh_level(&rows, origin, Point { x, y });
        prop_assert!(here < 4);
        prop_assert_eq!(mesh_level(&rows, origin, Point { x: x.saturating_add(8), y: y.saturating_add(8) }), here);
    }

    #[test]
    fn tiled_places_are_periodic(at in -10_000_i64..10_000, length in 1_u32..100, tiling in tiling()) {
        let whole = i64::from(length);
        let place = tiling.place(at, length);
        if tiling.once {
            prop_assert_eq!(place, u32::try_from(at).ok().filter(|at| *at < length));
        } else {
            let period = if tiling.folded { whole.saturating_mul(2) } else { whole };
            prop_assert!(place.is_some_and(|place| place < length));
            prop_assert_eq!(tiling.place(at.saturating_add(period), length), place);
        }
    }

    #[test]
    fn the_identity_samples_the_tiled_picture(x in 0_u32..1000, y in 0_u32..1000, width in 1_u32..50, height in 1_u32..50) {
        let tiling = Tiling { folded: false, once: false };
        let picture = Picture { size: Size { width, height }, across: tiling, down: tiling };
        let color = Warp::of(&Matrix::IDENTITY).map(|warp| picture.warped(&warp, Point { x, y }, |at| Ok::<_, Infallible>(at.y.saturating_mul(100).saturating_add(at.x))));
        prop_assert_eq!(color, Some(Ok(y.checked_rem(height).and_then(|row| x.checked_rem(width).map(|column| row.saturating_mul(100).saturating_add(column))).unwrap_or_default())));
    }

    #[test]
    fn only_near_whole_shifts_move(dx in -1000_i32..1000, dy in -1000_i32..1000, off in -0.015_f32..0.015) {
        let shifted = |dx: Real, dy: Real| Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, dx, dy]);
        let (x, y) = (Real::from_int(dx), Real::from_int(dy));
        let near = Real::from_bits(off.to_bits());
        prop_assert_eq!(whole_shift(&shifted(x + near, y)), Some((dx, dy)));
        prop_assert_eq!(whole_shift(&shifted(x + Real::HALF, y)), None);
    }

    #[test]
    fn a_stretch_keeps_what_all_three_hold(from in -100_i64..100, count in 0_u64..100, first in -100_i64..100, length in 0_i64..100, limit in 0_u32..100, at in 0_u32..200) {
        let span = Stretch { from, count }.within(Some(first..first.saturating_add(length)), limit);
        let place = i64::from(at);
        let drawn = place >= from && place < from.saturating_add_unsigned(count);
        prop_assert_eq!(span.contains(&at), drawn && (first..first.saturating_add(length)).contains(&place) && at < limit);
    }
}

proptest! {
    #[test]
    fn a_tiled_picture_repeats_from_its_corner(width in 1u32..64, height in 1u32..64, corner in -200i32..200, at in 0u32..400) {
        let plain = Tiling { folded: false, once: false };
        let picture = Picture { size: Size { width, height }, across: plain, down: plain };
        let (column, row) = (picture.column(at, corner), picture.row(at, corner));
        prop_assert_eq!(column, picture.column(at.wrapping_add(width), corner));
        prop_assert_eq!(row, picture.row(at.wrapping_add(height), corner));
        prop_assert!(column.is_some_and(|column| column < width));
    }
}
