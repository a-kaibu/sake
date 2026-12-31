//! ホストが順に行う段の並び。

use sake_winapi::error::WinError;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Ask;

use crate::dialog::keyboard::Follow;
use crate::message::Msg;

/// 順に行う列の一段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// WS_DISABLED を外す。
    Undisable(Hwnd),
    /// 値の引数のメッセージを送る。
    Send {
        /// 送り先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// WPARAM。
        wparam: u32,
        /// LPARAM。
        lparam: u32,
    },
    /// フォーカスを移す。
    Focus(Hwnd),
    /// 中身が (hwnd, 後ろの窓, 旗) の WINDOWPOS の WM_WINDOWPOSCHANGING を送る。
    Changing {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
    },
    /// 送るときのウィンドウの位置の WINDOWPOS の WM_WINDOWPOSCHANGED を送る。
    Changed {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// SWP_* の組。
        flags: u32,
    },
    /// 隠す。
    Hide(Hwnd),
    /// 最後のエラーを 0 にする。
    Succeed,
    /// 最後のエラーを書く。
    Error(WinError),
    /// 活性にする。
    Activate(Hwnd),
    /// 重なりの順の先頭に置く。
    Raise(Hwnd),
    /// 活性もフォーカスも何も送らずに失わせる。
    Retire(Hwnd),
    /// 値の引数のメッセージを送り、答えを次の [`Act::Follow`] へ渡す。
    Ask {
        /// 送り先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// WPARAM。
        wparam: u32,
        /// LPARAM。
        lparam: u32,
    },
    /// ダイアログの輪の取り出したメッセージ `message` の MSG の写しを lParam に、その wParam を渡して WM_GETDLGCODE を聞く。答えは
    /// [`Act::Ask`] と同じに渡す。
    AskKey {
        /// 送り先。
        hwnd: Hwnd,
        /// メッセージを取り出した輪のダイアログ ([`crate::dialog::state::Modal::key`] がそのメッセージを持つ)。
        dialog: Hwnd,
        /// WPARAM。
        wparam: u32,
    },
    /// 前の [`Act::Ask`] か [`Act::AskKey`] の答え (宛先が無ければ 0) を見て、続きの段を決める ([`crate::dialog::navigate::act`])。
    Follow(Follow),
    /// TranslateMessage をする。
    Translate(Msg),
    /// ウィンドウの持つキャレットの点滅を反転する。
    Blink(Hwnd),
    /// 背景を DC に消す WM_ERASEBKGND を送る。
    Erase(Hwnd),
    /// 面をホストへ見せる。
    Present(Hwnd),
    /// ウィンドウと見える子孫を見せる。
    ShowFamily(Hwnd),
    /// 子を更新の領域にする。
    Expose(Hwnd),
    /// フォーカスを外す。
    Unfocus,
    /// WS_DISABLED を付ける。
    Disable(Hwnd),
    /// 押しボタンの既定の印を替える。
    Default {
        /// ボタン。
        hwnd: Hwnd,
        /// 既定か。
        default: bool,
    },
    /// 描き直しの要るものにする。
    Invalidate(Hwnd),
    /// `from` の WM_NCACTIVATE (0) を送り、0 の答えは扱わない。
    Yield {
        /// 活性を手放すウィンドウ。
        from: Hwnd,
        /// 受け取るウィンドウ (lParam)。
        to: Hwnd,
    },
}

/// 列を順に行い、終われば `value` を返す頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sequence {
    /// 段。
    pub acts: Vec<Act>,
    /// 関数の戻り値。
    pub value: u32,
}

impl Ask for Sequence {
    type Reply = ();
}
