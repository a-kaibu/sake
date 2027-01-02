//! 追跡の輪が取り出したメッセージの扱い。

#[cfg(test)]
mod tests;

use super::Key;
use crate::message::Msg;
use crate::wm::{WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_QUIT, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP};

const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
/// 右と中のボタン、ホイールのメッセージの番号の初め (WM_RBUTTONDOWN)。
const OTHER_BUTTONS_FIRST: u32 = 0x0204;
/// 右と中のボタン、ホイールのメッセージの番号の終わり (WM_MOUSEHWHEEL)。
const OTHER_BUTTONS_LAST: u32 = 0x020E;

/// 左のボタンとマウスの動き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    /// 動き。
    Move,
    /// 押し。
    Press,
    /// 離し。
    Release,
}

/// 追跡の輪がメッセージにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Looped {
    /// WM_QUIT (測っていない)。
    Quit,
    /// キーを押した ([`virtual_key`] が追跡のキーでなければ WM_CHAR へ訳す)。
    KeyDown,
    /// 何もしない。二度目の押し (開いたメニューは開いたまま。guest/menubar.golden の bar.reclick) とキーの離し。
    Nothing,
    /// 文字。
    Char(u16),
    /// マウス。
    Pointer(Pointer),
    /// Alt と共のキー (測っていない)。
    AltKey,
    /// 左でないボタンかホイール (測っていない)。
    OtherButton,
    /// 宛先の手続きへ送る。
    Dispatch,
}

/// 取り出した `message` にすること。
///
/// WM_CHAR の文字は 16 ビットに収まらなければ最も大きい値。
#[must_use]
pub fn looped(message: &Msg) -> Looped {
    match message.message {
        WM_QUIT => Looped::Quit,
        WM_KEYDOWN => Looped::KeyDown,
        WM_KEYUP | WM_LBUTTONDBLCLK => Looped::Nothing,
        WM_CHAR => Looped::Char(sake_num::Clamped::clamped(message.wparam)),
        WM_MOUSEMOVE => Looped::Pointer(Pointer::Move),
        WM_LBUTTONDOWN => Looped::Pointer(Pointer::Press),
        WM_LBUTTONUP => Looped::Pointer(Pointer::Release),
        WM_SYSKEYDOWN | WM_SYSKEYUP | WM_SYSCHAR => Looped::AltKey,
        OTHER_BUTTONS_FIRST..=OTHER_BUTTONS_LAST => Looped::OtherButton,
        _ => Looped::Dispatch,
    }
}

/// 仮想キー `code` の追跡のキー。
#[must_use]
pub const fn virtual_key(code: u32) -> Option<Key> {
    match code {
        VK_RETURN => Some(Key::Enter),
        VK_ESCAPE => Some(Key::Escape),
        VK_LEFT => Some(Key::Left),
        VK_UP => Some(Key::Up),
        VK_RIGHT => Some(Key::Right),
        VK_DOWN => Some(Key::Down),
        _ => None,
    }
}
