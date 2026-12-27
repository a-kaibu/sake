use super::Stencil;
use proptest::prelude::*;
use sake_geom::{Point, Size};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_index_is_the_cell_of_the_shifted_position(width in 0u32..9, height in 0u32..9, start in (-10i32..10, -10i32..10), x in -20i64..20, y in -20i64..20) {
        let stencil = Stencil { size: Size { width, height }, origin: Point { x: 3, y: 4 }, start: Point { x: start.0, y: start.1 } };
        let cells: Vec<(i64, i64)> = (0..i64::from(height)).flat_map(|row| (0..i64::from(width)).map(move |column| (column, row))).collect();
        let wanted = (x.saturating_sub(3).saturating_add(i64::from(start.0)), y.saturating_sub(4).saturating_add(i64::from(start.1)));
        prop_assert_eq!(stencil.index(Point { x, y }), cells.iter().position(|&cell| cell == wanted));
    }
}
