//! 家族の規則の試験: 兄弟の辿り方と、点の動かし方 (性質試験)。

use proptest::prelude::*;

use super::super::Hwnd;
use super::{NotSibling, Role, moved_points, sibling};

#[test]
fn sibling_steps_follow_the_child_order() {
    let children = [Hwnd(10), Hwnd(11), Hwnd(12)];
    assert_eq!(sibling(&children, Hwnd(10), 2), Ok(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(12), 2), Ok(None));
    assert_eq!(sibling(&children, Hwnd(10), 3), Ok(None));
    assert_eq!(sibling(&children, Hwnd(12), 3), Ok(Some(Hwnd(11))));
    assert_eq!(sibling(&children, Hwnd(11), 0), Ok(Some(Hwnd(10))));
    assert_eq!(sibling(&children, Hwnd(11), 1), Ok(Some(Hwnd(12))));
    assert_eq!(sibling(&children, Hwnd(99), 2), Err(NotSibling));
    assert_eq!(sibling(&children, Hwnd(10), 5), Err(NotSibling));
}

proptest! {
    /// 点を動かしてから逆に動かすと元に戻り、x と y の語は交互に動く。
    #[test]
    fn points_move_by_the_origin_difference(points in proptest::collection::vec(any::<i32>(), 0..16), dx in any::<i32>(), dy in any::<i32>()) {
        let bytes: Vec<u8> = crate::guest::le_bytes(&points);
        let moved = moved_points(&bytes, dx, dy);
        prop_assert_eq!(moved.len(), bytes.len());
        for (index, (word, value)) in moved.as_chunks::<4>().0.iter().zip(&points).enumerate() {
            let got = i32::from_le_bytes(*word);
            let delta = if index % 2 == 0 { dx } else { dy };
            prop_assert_eq!(got, value.wrapping_add(delta));
        }
        prop_assert_eq!(moved_points(&moved, dx.wrapping_neg(), dy.wrapping_neg()), bytes);
    }
}

/// 開く一覧を持つのは、システムのコンボボックスと、COMBOBOX を受け継いだ欄の一覧のウィンドウだけ。
#[test]
fn combo_lists_are_told_apart() {
    use crate::win::user32::derived::Derived;
    let derived = |derived| Role::Derived(Box::new(derived)).combo_list();
    assert!(derived(Derived::DropList));
    assert!(!derived(Derived::Button { font: 0 }));
    assert!(!Role::Guest.combo_list());
    assert!(!Role::Screen.combo_list());
}
