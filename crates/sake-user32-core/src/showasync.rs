//! ShowWindowAsync (Windows 実機 guest/showasync.golden)。
//!
//! 持ち主のスレッドの列に積んで返る。見せる・隠すは、持ち主のスレッドが投函の尽きた取り出しで行う。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_winapi::args::{Hwnd, ShowCommand};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use crate::stray::{Strays, missing};
use crate::windows::Windows;

/// ShowWindowAsync の状態。
pub struct Posting<'a> {
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
}

/// DLL が持ち主のスレッド `thread` の列に表示の指定を積む頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// ウィンドウの持ち主のスレッド。
    pub thread: ThreadId,
    /// 表示の指定 (SW_*)。
    pub command: u32,
}

impl Ask for Post {
    type Reply = ();
}

/// `ShowWindowAsync(hwnd, command)`。
///
/// # 契約
/// - 後: 無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE。あれば持ち主のスレッドへの [`Post`] を頼んで TRUE (最後のエラーは変えない) @test(only_a_window_is_posted_to_its_thread) @test(sake::guests showasync::the_default_host_matches_windows)
pub struct ShowWindowAsync;

impl Operation for ShowWindowAsync {
    type Args = (Hwnd, ShowCommand);
    type State<'a> = Posting<'a>;
    type Ask = Post;
    type Next = ();

    fn start(view: Posting<'_>, (hwnd, command): Self::Args) -> Result<Step<Post, ()>, Halt> {
        let Some(window) = view.windows.get(&hwnd) else { return missing(&view.strays, hwnd, FALSE).map(Step::Done) };
        Ok(Step::Ask(Post { hwnd, thread: window.thread, command: command.0 }, ()))
    }

    fn resume(_: Posting<'_>, (): (), (): ()) -> Result<Step<Post, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
