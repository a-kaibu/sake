//! 入力の列に並ぶもの: 入力のメッセージの種類と、列の一つと、二度押しの判定のための最後の押し。

use sake_geom::Point;
use sake_host::Button;
use sake_input_core::key::Vk;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::message::{Msg, TickCount};
use crate::rawdata::Raw;

/// WM_MOUSEMOVE。
pub const WM_MOUSEMOVE: u32 = 0x0200;
/// WM_KEYDOWN。
pub const WM_KEYDOWN: u32 = 0x0100;
/// WM_KEYUP。
pub const WM_KEYUP: u32 = 0x0101;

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
