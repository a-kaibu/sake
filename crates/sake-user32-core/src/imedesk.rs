//! 入力文脈の DLL (imm32) が見る user32 の状態の口。user32 の状態が実装する。

use kome::ThreadId;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;

use crate::cases::User32Case;
use crate::send::Windows;

/// imm32 の見る user32 の状態。
pub trait Desk: Windows {
    /// スレッド `thread` のフォーカスのあるウィンドウ。
    fn focus(&self, thread: ThreadId) -> Option<Hwnd>;
    /// ウィンドウ `hwnd` に付け替えた入力文脈。0 は外したもの、`None` は付け替えていない。
    fn association(&self, hwnd: Hwnd) -> Option<u32>;
    /// ウィンドウ `hwnd` の入力文脈を付け替える。`None` はスレッドの既定へ戻す。
    fn associate(&mut self, hwnd: Hwnd, context: Option<u32>);
    /// スレッド `thread` の既定の IME のウィンドウ。まだ無ければ作り、ウィンドウの無いスレッドは `None`。
    ///
    /// # Errors
    ///
    /// ハンドルが尽きた。
    fn default_window(&mut self, thread: ThreadId) -> Result<Option<Hwnd>, kome::Resource>;
    /// ウィンドウの表に無いハンドル `hwnd` の最後のエラー。
    ///
    /// # Errors
    ///
    /// 表に無くても Windows では本当のウィンドウである番号。
    fn stray(&self, hwnd: Hwnd) -> Result<WinError, User32Case>;
}
