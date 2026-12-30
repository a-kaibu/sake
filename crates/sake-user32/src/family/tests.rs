//! 家族の規則の試験: 開く一覧の見分け。

use super::Role;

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
