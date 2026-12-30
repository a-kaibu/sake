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

/// 一時の入れ物を LPARAM に貸して手続きを呼ぶ頼み。入れ物は呼ぶ前に `block` を写して作り、戻った中身を読み戻してから返す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lend {
    /// 送り先。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: MessageNumber,
    /// WPARAM。
    pub wparam: Wparam,
    /// 入れ物の中身。
    pub block: Vec<u8>,
    /// 呼ぶ前に最後のエラーを 0 にするか。手続きが変えた最後のエラーは、関数の終わりまで残る。
    pub clears_error: bool,
}

/// [`Lend`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lent {
    /// 手続きの戻り値。
    pub result: Lresult,
    /// 戻った入れ物の中身。
    pub block: Vec<u8>,
}

impl Ask for Lend {
    type Reply = Lent;
}

/// 関数の見るウィンドウの一覧。
pub trait Windows {
    /// ウィンドウ `hwnd` を作ったスレッド。無ければ `None`。
    fn thread_of(&self, hwnd: Hwnd) -> Option<kome::ThreadId>;
}
