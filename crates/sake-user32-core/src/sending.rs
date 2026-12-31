//! SendMessageA・SendMessageW の送り先の決め方。
//!
//! 引数の形を呼んだ幅から手続きの幅へ写すのは、頼みを果たす側が行う。

use kome::ThreadId;
use sake_winapi::args::{Hwnd, Lresult, MessageNumber};
use sake_winapi::portable::{MessageWparam, ProcedureLparam};
use sake_winapi::step::Ask;

use crate::cases::User32Case;

pub mod calls;
pub mod notices;
pub mod timeout;
#[cfg(test)]
mod tests;

/// 呼んだスレッドの既定の IME のウィンドウかを答える状態。
pub trait ImeDefault {
    /// `hwnd` がスレッド `thread` の既定の IME のウィンドウなら真。
    ///
    /// # Errors
    ///
    /// 別のスレッドの IME のウィンドウと、既定でない IME のウィンドウ (送るのを測っていない)。
    fn default_window(&self, hwnd: Hwnd, thread: ThreadId) -> Result<bool, User32Case>;
}

/// 送る番号と引数 (呼んだ幅の値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Letter {
    /// 番号。
    pub message: MessageNumber,
    /// WPARAM。
    pub wparam: MessageWparam,
    /// LPARAM。
    pub lparam: ProcedureLparam,
}

/// SendMessage が関数の外へ頼むこと。手続きの答えが、そのまま関数の答えになる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendAsk {
    /// 呼んだスレッドの既定の IME のウィンドウへ送る。
    Ime {
        /// 送る関数の名前。
        api: &'static str,
        /// 送るもの。
        letter: Letter,
    },
    /// ウィンドウの手続きへ送る。
    Window {
        /// 送る関数の名前。
        api: &'static str,
        /// ウィンドウを作ったスレッド。
        owner: ThreadId,
        /// 送り先。
        hwnd: Hwnd,
        /// 送るもの。
        letter: Letter,
    },
}

impl Ask for SendAsk {
    type Reply = Lresult;
}
