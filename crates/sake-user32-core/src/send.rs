//! ウィンドウの手続きへの送り。

use sake_winapi::args::{Hwnd, Lparam, Lresult, MessageNumber, Wparam};
use sake_winapi::step::Ask;

/// ウィンドウの手続きを呼ぶ頼み (SendMessage)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Send {
    /// 送り先。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: MessageNumber,
    /// WPARAM。
    pub wparam: Wparam,
    /// LPARAM。
    pub lparam: Lparam,
}

impl Ask for Send {
    type Reply = Lresult;
}

/// 関数の見るウィンドウの一覧。
pub trait Windows {
    /// ウィンドウ `hwnd` を作ったスレッド。無ければ `None`。
    fn thread_of(&self, hwnd: Hwnd) -> Option<kome::ThreadId>;
}
