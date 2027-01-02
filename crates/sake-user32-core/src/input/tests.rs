use super::{cursor_within, modifying, mouse_keys};
use crate::keys::{Keys, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT};
use proptest::prelude::*;
use sake_geom::{Point, Size};

/// 押したキー (左右の無い番号) の組から作る状態。
fn held(pressed: [bool; 8]) -> Keys {
    let mut keys = Keys::default();
    for (down, vk) in pressed.into_iter().zip([VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]) {
        if down {
            keys.press_async(vk, None, true);
        }
    }
    keys
}

proptest! {
    #[test]
    fn the_mouse_word_has_one_bit_for_each_held_button(pressed: [bool; 8]) {
        let [left, right, middle, shift, control, ..] = pressed;
        let wanted = u32::from(left) | u32::from(right) << 1 | u32::from(shift) << 2 | u32::from(control) << 3 | u32::from(middle) << 4;
        prop_assert_eq!(mouse_keys(&held(pressed)), wanted);
    }

    #[test]
    fn either_windows_key_counts(pressed: [bool; 8]) {
        let [_, _, _, shift, control, alt, left_win, right_win] = pressed;
        let got = modifying(&held(pressed));
        prop_assert_eq!((got.shift, got.control, got.alt, got.win), (shift, control, alt, left_win || right_win));
    }

    #[test]
    fn the_cursor_stays_on_the_screen(x: i32, y: i32, width in 1..10_000_i32, height in 1..10_000_i32) {
        let at = cursor_within(Size { width, height }, Point { x, y });
        prop_assert!((0..width).contains(&at.x) && (0..height).contains(&at.y));
        if (0..width).contains(&x) {
            prop_assert_eq!(at.x, x);
        } else {
            prop_assert_eq!(at.x, if x < 0 { 0 } else { width.saturating_sub(1) });
        }
    }
}
