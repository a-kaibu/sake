//! 家族の規則の試験: 兄弟の辿り方と、開く一覧の見分け。

use super::super::Hwnd;
use super::{NotSibling, Role, sibling};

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

/// 開く一覧を持つのは、システムのコンボボックスと、COMBOBOX を受け継いだ欄の一覧のウィンドウだけ。
#[test]
fn combo_lists_are_told_apart() {
    use crate::derived::Derived;
    let derived = |derived| Role::Derived(Box::new(derived)).combo_list();
    assert!(derived(Derived::DropList));
    assert!(!derived(Derived::Button { font: 0 }));
    assert!(!Role::Guest.combo_list());
    assert!(!Role::Screen.combo_list());
}
