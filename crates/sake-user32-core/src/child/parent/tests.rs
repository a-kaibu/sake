use proptest::prelude::*;

use super::*;

/// 家族と寿命と枠の有無の表 (Windows 実機の順に手で書いた答え)。
#[test]
fn corners_follow_the_measured_table() {
    let child = Family::Child { parent: Hwnd(1), id: 2 };
    let table = [
        (Family::Top, Life::Alive, 0, Some(Corner::Client)),
        (child, Life::Destroying, 0x200, Some(Corner::Client)),
        (child, Life::Freeing, 0, Some(Corner::Client)),
        (Family::Top, Life::Unborn, 0x200, Some(Corner::Screen)),
        (Family::Owned { owner: Hwnd(1) }, Life::Unborn, 0, Some(Corner::Screen)),
        (Family::Top, Life::Creating, 0x200, Some(Corner::Client)),
        (child, Life::Creating, 0, Some(Corner::Client)),
        (child, Life::Unborn, 0, Some(Corner::Client)),
        (child, Life::Creating, 0x200, None),
        (child, Life::Unborn, 0x200, None),
    ];
    for (family, life, ex_style, expected) in table {
        assert_eq!(corner(Parent { family, life, ex_style }), expected, "{family:?} {life:?} {ex_style:#x}");
    }
}

proptest! {
    #[test]
    fn only_a_child_parent_is_told(parent in any::<u32>(), ex_style in any::<u32>()) {
        let silent = (ex_style >> 2) & 1 == 1;
        prop_assert_eq!(told(Family::Child { parent: Hwnd(parent), id: 0 }, ex_style), (!silent).then_some(Hwnd(parent)));
        prop_assert_eq!(told(Family::Owned { owner: Hwnd(parent) }, ex_style), None);
        prop_assert_eq!(told(Family::Top, ex_style), None);
    }
}
