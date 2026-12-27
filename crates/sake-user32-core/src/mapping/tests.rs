use proptest::prelude::*;
use sake_geom::Point;

use super::*;

proptest! {
    /// 点を動かしてから逆に動かすと元に戻り、x と y の語は交互に動く。
    #[test]
    fn points_move_by_the_origin_difference(points in proptest::collection::vec(any::<i32>(), 0..16), dx in any::<i32>(), dy in any::<i32>()) {
        let by = Point { x: dx, y: dy };
        let bytes: Vec<u8> = points.iter().flat_map(|value| value.to_le_bytes()).collect();
        let moved = moved_points(&bytes, by);
        prop_assert_eq!(moved.len(), bytes.len());
        for (index, (word, value)) in moved.as_chunks::<4>().0.iter().zip(&points).enumerate() {
            let got = i32::from_le_bytes(*word);
            let delta = if index % 2 == 0 { dx } else { dy };
            prop_assert_eq!(got, value.wrapping_add(delta));
        }
        let back = Point { x: dx.wrapping_neg(), y: dy.wrapping_neg() };
        prop_assert_eq!(moved_points(&moved, back), bytes);
        let origin = Point { x: dx, y: dy };
        let corner = Point { x: dy, y: dx };
        let near = relative(corner, origin);
        prop_assert_eq!(Point { x: near.x.wrapping_add(dx), y: near.y.wrapping_add(dy) }, corner);
    }

    #[test]
    fn the_answer_packs_both_differences(x in any::<i32>(), y in any::<i32>(), count in any::<u32>()) {
        let got = point_word(Point { x, y });
        prop_assert_eq!(got & 0xFFFF, x.cast_unsigned() & 0xFFFF);
        prop_assert_eq!(got >> 16, y.cast_unsigned() & 0xFFFF);
        prop_assert_eq!(u64::from(points_bytes(count)), (u64::from(count) * 8).min(u64::from(u32::MAX)));
    }

    #[test]
    fn wide_differences_are_exact(a in any::<i32>(), b in any::<i32>()) {
        let got = wide_difference(Point { x: a, y: b }, Point { x: b, y: a });
        prop_assert_eq!(i128::from(got.x), i128::from(a).saturating_sub(i128::from(b)));
        prop_assert_eq!(i128::from(got.y), i128::from(b).saturating_sub(i128::from(a)));
    }
}
