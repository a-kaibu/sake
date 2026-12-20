//! 家族の規則の試験: 兄弟の辿り方と、点の動かし方 (性質試験)。

use proptest::prelude::*;

use super::super::Hwnd;
use super::{moved_points, sibling};

#[test]
fn sibling_steps_follow_the_child_order() {
    let children = [Hwnd(10), Hwnd(11), Hwnd(12)];
    assert_eq!(sibling(&children, Hwnd(10), 2), Some(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(12), 2), Some(None));
    assert_eq!(sibling(&children, Hwnd(10), 3), Some(None));
    assert_eq!(sibling(&children, Hwnd(12), 3), Some(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(11), 0), Some(Some(Hwnd(10))));
    assert_eq!(sibling(&children, Hwnd(11), 1), Some(Some(Hwnd(12))));
    assert_eq!(sibling(&children, Hwnd(99), 2), None);
    assert_eq!(sibling(&children, Hwnd(10), 5), None);
}

proptest! {
    /// 点を動かしてから逆に動かすと元に戻り、x と y の語は交互に動く。
    #[test]
    fn points_move_by_the_origin_difference(points in proptest::collection::vec(any::<i32>(), 0..16), dx in any::<i32>(), dy in any::<i32>()) {
        let bytes: Vec<u8> = points.iter().flat_map(|value| value.to_le_bytes()).collect();
        let moved = moved_points(&bytes, dx, dy);
        prop_assert_eq!(moved.len(), bytes.len());
        for (index, (word, value)) in moved.chunks_exact(4).zip(&points).enumerate() {
            let got = i32::from_le_bytes(word.try_into().unwrap());
            let delta = if index % 2 == 0 { dx } else { dy };
            prop_assert_eq!(got, value.wrapping_add(delta));
        }
        prop_assert_eq!(moved_points(&moved, dx.wrapping_neg(), dy.wrapping_neg()), bytes);
    }
}
