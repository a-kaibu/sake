//! 整数の点を受ける関数は、最も近い REAL に直した点を足す。

use super::*;

proptest! {
    #[test]
    fn whole_points_are_the_nearest_reals(values in any::<[i32; 8]>()) {
        let mut world = World::new();
        let path = world.new_path(0);
        let points: Vec<Point> = values.as_chunks::<2>().0.iter().map(|&[x, y]| Point { x: Real::from_int(x), y: Real::from_int(y) }).collect();
        let mut expected = Path::new(0);
        let [x1, y1, x2, y2, x3, y3, x4, y4] = values.map(Coord);
        prop_assert_eq!(add_path_bezier_i(world.state(true), (path, x1, y1, x2, y2, x3, y3, x4, y4)), Ok(status(expected.add_beziers(&points))));
        prop_assert!(world.memory.put_words(POINTS, &values.map(i32::cast_unsigned)).is_some());
        let at = Va::new(POINTS);
        prop_assert_eq!(add_path_line2_i(world.state(true), (path, at, DataLength(4))), Ok(status(expected.add_lines(&points))));
        prop_assert_eq!(add_path_beziers_i(world.state(true), (path, at, DataLength(4))), Ok(status(expected.add_beziers(&points))));
        prop_assert_eq!(world.path(path).nodes, expected.nodes);
    }
}
