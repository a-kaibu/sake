//! ボタンのメッセージの番号と仮想キー。

use sake::host::{Button, Vk};

use super::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, WM_LBUTTONDOWN};

/// ボタンのメッセージの番号 (押したか離したか)。
pub(super) const fn button_message(button: Button, down: bool) -> u32 {
    let base = match button {
        Button::Left => WM_LBUTTONDOWN,
        Button::Right => 0x0204,
        Button::Middle => 0x0207,
    };
    if down { base } else { base.wrapping_add(1) }
}

/// ボタンの仮想キー。
pub(super) const fn button_vk(button: Button) -> Vk {
    match button {
        Button::Left => VK_LBUTTON,
        Button::Right => VK_RBUTTON,
        Button::Middle => VK_MBUTTON,
    }
}
