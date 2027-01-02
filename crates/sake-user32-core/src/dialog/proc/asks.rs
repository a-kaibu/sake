//! DefDlgProc の見るもの、外への頼み、続き。

use sake_winapi::encoding::Encoding;
use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::portable::ProcedureLparam;
use sake_winapi::step::{Ask, MessageAnswer};
use sake_winapi::word::Word;

use crate::dialog::end::Sequence;
use crate::dialog::keyboard::Keyboard;

/// DefDlgProc の見るものと変えるもの。
pub trait Procedures: Keyboard {
    /// DWLP_DLGPROC の手続き (無ければ 0)。
    fn dlgproc(&self, hwnd: Hwnd, width: Word) -> u32;
    /// DWLP_MSGRESULT (32 ビットのプログラムの値は符号で広げる)。
    fn result(&self, hwnd: Hwnd, width: Word) -> MessageAnswer;
    /// DWLP_MSGRESULT を 0 にする。
    fn clear_result(&mut self, hwnd: Hwnd, width: Word);
    /// MessageBox の箱か。
    fn message_box(&self, hwnd: Hwnd) -> bool;
    /// ゲストのクラスの、ダイアログの欄を持つウィンドウか。
    fn holds_dialog_words(&self, hwnd: Hwnd) -> bool;
    /// 活性でなくなったことがあるか。
    fn deactivated(&self, hwnd: Hwnd) -> bool;
    /// スレッドのカーソルを矢印にする。
    fn point_arrow(&mut self, thread: ThreadId);
}

/// 一つのメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Letter {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// 一つ目の引数。
    pub wparam: u64,
    /// 二つ目の引数と、呼んだプログラムの番地の幅。幅を知らずに 32 ビットの処理へ渡せないように、組で持つ。
    pub lparam: ProcedureLparam,
}

/// DefDlgProc の外への頼み。答えは手続きか箱の答えで、扱わなければ `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefAsk {
    /// ダイアログの手続き `target` を呼ぶ。
    Call {
        /// 手続き。
        target: u32,
        /// 渡すもの。
        letter: Letter,
    },
    /// MessageBox の箱の手続き。
    MessageBox(Letter),
    /// DefWindowProc (文字種 `encoding`)。
    Window {
        /// 関数の文字種。
        encoding: Encoding,
        /// 渡すもの。
        letter: Letter,
        /// 先に消すフォント (WM_NCDESTROY のテンプレートのフォント)。
        font: Option<u32>,
    },
    /// 送りの列を行う。
    Run(Sequence),
    /// 自分へ WM_CTLCOLORDLG を送り、答えのブラシで DC のクライアントを塗る。
    Erase {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC。
        dc: u32,
    },
    /// WM_CTLCOLOR* の既定の処理。
    Color {
        /// 番号。
        message: u32,
        /// DC。
        dc: u32,
    },
}

impl Ask for DefAsk {
    type Reply = Option<MessageAnswer>;
}

/// DefDlgProc の借りる状態。
pub struct Proceeding<'a> {
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// ダイアログと画面の状態。
    pub state: &'a mut dyn Procedures,
}

/// 続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// ダイアログの手続きが戻った。
    Called {
        /// 関数の文字種。
        encoding: Encoding,
        /// 渡したもの。
        letter: Letter,
    },
    /// MessageBox の箱が扱わなかった。
    Boxed {
        /// 関数の文字種。
        encoding: Encoding,
        /// 渡したもの。
        letter: Letter,
    },
    /// 頼みの答えをそのまま返す。
    Answered,
}
