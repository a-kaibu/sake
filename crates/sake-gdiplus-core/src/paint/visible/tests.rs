//! 見えるかの判定の性質。

use proptest::prelude::*;
use sake_gdiplus_rules::Point;
use sake_gdiplus_rules::path::{Node, Path};
use sake_vector::real::Real;
use sake_winapi::args::{Coord, Extent, GpGraphics, GpPath};
use sake_winapi::guest::Va;

use super::*;
use crate::objects::answer;
use crate::paint::tests::World;
use crate::testing::BASE;

proptest! {
    #[test]
    fn the_pixels_of_an_image_are_visible(x in -6_i32..10, y in -6_i32..10, width in 0_i32..6, height in 0_i32..6) {
        let mut world = World::new(0);
        let out = Va::new(BASE.wrapping_add(128));
        let graphics = GpGraphics(1);
        let (x_real, y_real) = (Real::from_int(x), Real::from_int(y));
        let inside = |at: i32| (0..4).contains(&at);
        let point = inside(x) && inside(y);
        prop_assert_eq!(is_visible_point_i(world.state(), (graphics, Coord(x), Coord(y), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(point)));
        prop_assert_eq!(is_visible_point(world.state(), (graphics, x_real, y_real, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(point)));
        let spans = |at: i32, size: i32| size > 0 && at < 4 && at.saturating_add(size) > 0;
        let rect = spans(x, width) && spans(y, height);
        prop_assert_eq!(is_visible_rect_i(world.state(), (graphics, Coord(x), Coord(y), Extent(width), Extent(height), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(rect)));
        prop_assert_eq!(is_visible_rect(world.state(), (graphics, x_real, y_real, Real::from_int(width), Real::from_int(height), out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(rect)));
        prop_assert_eq!(is_visible_point(world.state(), (graphics, x_real, y_real, Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }

    #[test]
    fn the_pixels_of_a_path_are_visible(x in -3_i32..12, y in -3_i32..12) {
        let mut world = World::new(0);
        let mut path = Path::new(0);
        path.nodes = [(0, 0, 0), (8, 0, 1), (8, 8, 1), (0, 8, 0x81)].map(|(x, y, kind)| Node { at: Point { x: Real::from_int(x), y: Real::from_int(y) }, kind }).to_vec();
        world.paths.insert(3, path);
        let out = Va::new(BASE.wrapping_add(128));
        let inside = (0..8).contains(&x) && (0..8).contains(&y);
        let (path, none) = (GpPath(3), GpGraphics(0));
        prop_assert_eq!(is_visible_path_point_i(world.state(), (path, Coord(x), Coord(y), none, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(inside)));
        prop_assert_eq!(is_visible_path_point(world.state(), (path, Real::from_int(x), Real::from_int(y), none, out)), Ok(answer(Status::Ok)));
        prop_assert_eq!(world.memory.read(out.get()), Some(u32::from(inside)));
        prop_assert_eq!(is_visible_path_point(world.state(), (path, Real::from_int(x), Real::from_int(y), none, Va::new(0))), Ok(answer(Status::InvalidParameter)));
    }
}
