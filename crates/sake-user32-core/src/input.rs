//! 入力の列に並ぶもの: 入力のメッセージの種類と、列の一つと、二度押しの判定のための最後の押し。

use sake_geom::{Point, Size};
use sake_host::Button;
use sake_input_core::key::Vk;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::hotkey::Modifying;
use crate::keys::{Keys, VK_CONTROL, VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN, VK_SHIFT};
use crate::message::{Msg, TickCount};
use crate::rawdata::Raw;

/// WM_MOUSEMOVE。
pub use crate::wm::WM_MOUSEMOVE;
/// WM_KEYDOWN。
pub use crate::wm::WM_KEYDOWN;
/// WM_KEYUP。
pub use crate::wm::WM_KEYUP;

/// 入力のメッセージの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// キー。
    Key {
        /// 左右の区別のある仮想キー。
        side: Option<Vk>,
        /// 押したか。
        down: bool,
        /// VK_PACKET の文字。
        packet: Option<u16>,
    },
    /// マウスの動きとボタン。
    Mouse {
        /// ボタンと押したか。
        button: Option<(Button, bool)>,
        /// SetCapture のウィンドウへ送るか (当たりを確かめず、カーソルも決めない)。
        captured: bool,
    },
    /// ホイール。`hit` はカーソルの下のウィンドウ (WM_NCHITTEST を送る先)。
    Wheel {
        /// カーソルの下のウィンドウ。
        hit: Hwnd,
    },
    /// TrackMouseEvent の WM_MOUSELEAVE (当たりを確かめず、カーソルも決めない)。
    Leave,
    /// 登録した機器の生の入力 (WM_INPUT。当たりを確かめない)。
    Raw(Raw),
}

/// 入力の列の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Queued {
    /// 列の中で一意の番号。
    pub serial: u64,
    /// メッセージ。
    pub message: Msg,
    /// 種類。
    pub kind: Kind,
    /// SendInput の dwExtraInfo (装置からの入力は 0。GetMessageExtraInfo が答える)。
    pub extra: u32,
}

/// 二度押しの判定のための、最後に押したボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Click {
    /// ボタン。
    pub button: Button,
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 時刻 (GetTickCount の値)。
    pub time: TickCount,
    /// 位置 (画面の座標)。
    pub pt: Point<i32>,
}

/// 押しているマウスのボタンと Shift・Ctrl の MK_* の組。
#[must_use]
pub fn mouse_keys(keys: &Keys) -> u32 {
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
    let mut mk = 0;
    for (vk, flag) in [(VK_LBUTTON, MK_LBUTTON), (VK_RBUTTON, MK_RBUTTON), (VK_SHIFT, MK_SHIFT), (VK_CONTROL, MK_CONTROL), (VK_MBUTTON, MK_MBUTTON)] {
        if keys.down(vk) {
            mk |= flag;
        }
    }
    mk
}

/// 押している修飾キー。
#[must_use]
pub fn modifying(keys: &Keys) -> Modifying {
    Modifying { shift: keys.down(VK_SHIFT), control: keys.down(VK_CONTROL), alt: keys.down(VK_MENU), win: keys.down(VK_LWIN) || keys.down(VK_RWIN) }
}

/// 大きさ `screen` の画面の内へ収めた、`at` に最も近い点。
#[must_use]
pub fn cursor_within(screen: Size<i32>, at: Point<i32>) -> Point<i32> {
    Point { x: at.x.min(screen.width.saturating_sub(1)).max(0), y: at.y.min(screen.height.saturating_sub(1)).max(0) }
}

/// MK_LBUTTON。
pub const MK_LBUTTON: u32 = 0x0001;
/// MK_RBUTTON。
pub const MK_RBUTTON: u32 = 0x0002;
/// MK_SHIFT。
pub const MK_SHIFT: u32 = 0x0004;
/// MK_CONTROL。
pub const MK_CONTROL: u32 = 0x0008;
/// MK_MBUTTON。
pub const MK_MBUTTON: u32 = 0x0010;

#[cfg(test)]
mod tests;
