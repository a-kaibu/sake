use proptest::prelude::*;

use super::*;

fn tl([x, y]: [f32; 2], z: f32) -> impl Iterator<Item = u8> {
    [x, y, z, 1.0, 0.0, 0.0, 0.0, 0.0].into_iter().flat_map(f32::to_le_bytes)
}

fn triangle(corners: [[f32; 2]; 3], z: f32) -> Vec<u8> {
    corners.into_iter().flat_map(|at| tl(at, z)).collect()
}

proptest! {
    #[test]
    fn only_clockwise_triangles_are_hit(column in -2i32..16, row in -2i32..16) {
        let at = At { column, row };
        let covered = column >= 2 && row >= 2 && column.saturating_add(row) < 16;
        let found = hits(&triangle([[2.0, 2.0], [14.0, 2.0], [2.0, 14.0]], 0.5), 36, at);
        let expected = if covered { vec![Hit { offset: 36, depth: 0.5f32.to_bits() }] } else { vec![] };
        prop_assert_eq!(found, Ok(expected));
        let reversed = hits(&triangle([[2.0, 2.0], [2.0, 14.0], [14.0, 2.0]], 0.5), 36, at);
        prop_assert_eq!(reversed, Ok(vec![]));
    }

    #[test]
    fn the_order_of_the_corners_does_not_move_the_cover(points in prop::array::uniform3(prop::array::uniform2(0u8..16)), column in 0i32..16, row in 0i32..16) {
        let [a, b, c] = points.map(|point| point.map(f32::from));
        let at = At { column, row };
        let first = hits(&triangle([a, b, c], 0.25), 0, at);
        prop_assert_eq!(&first, &hits(&triangle([b, c, a], 0.25), 0, at));
        prop_assert_eq!(&first, &hits(&triangle([c, a, b], 0.25), 0, at));
    }

    #[test]
    fn records_are_written_only_when_all_fit(total in 0u32..6, room in 0u32..8) {
        let found: Vec<Hit> = (0..total).map(|at| Hit { offset: at.saturating_mul(RECORD), depth: 0 }).collect();
        let (count, bytes) = answer(&found, room);
        prop_assert_eq!(count, total);
        let expected = if room >= total { found.len().saturating_mul(PICK_RECORD) } else { 0 };
        prop_assert_eq!(bytes.len(), expected);
    }
}
