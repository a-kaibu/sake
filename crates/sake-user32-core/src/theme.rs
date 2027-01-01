//! 視覚スタイルの指定 (uxtheme の `SetWindowTheme`)。Windows 実機 (CI) の答えは guest/wintheme.golden。
//!
//! 子のウィンドウは、手続きに `WM_THEMECHANGED` (wParam は -1 で x64 では符号を広げる、lParam は 0x80000001) だけが届き、
//! 最後のエラーは変わらない。アプリの名前があれば、整数のアトムのプロパティを一つ置き、NULL なら外す。題名の欄も大きさを変える
//! 枠も無い子でないウィンドウも同じ (guest/themepop.golden)。題名の欄か枠のあるものは枠の測り直しが続き、空の名前とクラスの並びは
//! `OpenThemeData` の答えを変える。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::props::WindowProps;
use crate::styles::{WS_BORDER, WS_CAPTION, WS_THICKFRAME};
use crate::windows::Windows;

sake_core::cases! {
    /// 測っていない SetWindowTheme の形。
    ThemeCase {
        FramedWindow = "題名の欄か枠のある子でないウィンドウの SetWindowTheme",
        ClassList = "クラスの並びを指定する SetWindowTheme",
        EmptyName = "空の名前の SetWindowTheme",
        UnreadableName = "読めない名前の SetWindowTheme",
        OtherThread = "別のスレッドのウィンドウの SetWindowTheme",
    }
}

/// `WS_CHILD`。
const WS_CHILD: u32 = 0x4000_0000;
/// 題名の欄と枠の様式 (`WS_CAPTION` は `WS_BORDER` を含む)。
const FRAMES: u32 = WS_CAPTION | WS_BORDER | WS_THICKFRAME;
/// アプリの名前を指定した印のプロパティの整数のアトム (列挙には番号で現れる。C000 以上は文字列のアトムの範囲)。
const APP_NAME_PROP: u16 = 0xBFF0;
/// 印のプロパティのデータ (実機は 0 でない値)。
const MARKED: u32 = 1;
/// アプリの名前の長さの上限。
const NAME_LIMIT: usize = 260;
/// `E_HANDLE`。
const E_HANDLE: u32 = 0x8007_0006;
/// `S_OK`。
const S_OK: u32 = 0;

/// `WM_THEMECHANGED`。
pub const WM_THEMECHANGED: u32 = 0x031A;
/// `WM_THEMECHANGED` の wParam と lParam。
pub const CHANGED: (u32, u32) = (0xFFFF_FFFF, 0x8000_0001);

/// `SetWindowTheme` の借りる状態と、呼んだプログラムのメモリ。
pub struct View<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// ウィンドウのプロパティ。
    pub props: &'a mut WindowProps,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 手続きへ `WM_THEMECHANGED` を送る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed {
    /// 送り先のウィンドウ。
    pub hwnd: Hwnd,
    /// その手続き。
    pub target: u32,
}

impl Ask for Changed {
    type Reply = ();
}

/// 手続きから戻る所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Returning;

/// `SetWindowTheme(ウィンドウ, アプリの名前, クラスの並び)`。
///
/// # 契約
/// - 拒む: 題名の欄か枠のある子でないウィンドウ、別のスレッドのウィンドウ、クラスの並び、空か読めないか長すぎる名前
/// - 後: ウィンドウでなければ `E_HANDLE`。他は名前のプロパティを置き換え、手続きへ `WM_THEMECHANGED` を送り、戻ったら `S_OK` @test(a_name_marks_the_window_and_asks_once) @test(sake::guests wintheme::the_default_host_matches_windows) @test(sake::guests themepop::the_default_host_matches_windows)
pub struct SetWindowTheme;

impl Operation for SetWindowTheme {
    type Args = (Hwnd, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Changed;
    type Next = Returning;

    fn start(mut view: View<'_>, (hwnd, app, ids): Self::Args) -> Result<Step<Changed, Returning>, Halt> {
        let refused = |case: ThemeCase| Halt::Refused(case.into());
        let Some(window) = view.windows.get(&hwnd) else { return Ok(Step::Done(Answer::new(E_HANDLE))) };
        if window.thread != view.thread {
            return Err(refused(ThemeCase::OtherThread));
        }
        if window.style & WS_CHILD == 0 && window.style & FRAMES != 0 {
            return Err(refused(ThemeCase::FramedWindow));
        }
        if ids.get() != 0 {
            return Err(refused(ThemeCase::ClassList));
        }
        let named = app.get() != 0;
        if named {
            let text = view.guest.wide_string(app, NAME_LIMIT)?.ok_or(refused(ThemeCase::UnreadableName))?;
            if text.is_empty() {
                return Err(refused(ThemeCase::EmptyName));
            }
        }
        let target = window.proc_addr;
        view.props.mark(hwnd, APP_NAME_PROP, named.then_some(MARKED));
        Ok(Step::Ask(Changed { hwnd, target }, Returning))
    }

    fn resume(_: View<'_>, Returning: Returning, (): ()) -> Result<Step<Changed, Returning>, Halt> {
        Ok(Step::Done(Answer::new(S_OK)))
    }
}
