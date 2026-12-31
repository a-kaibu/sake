//! GetCapture・SetCapture・ReleaseCapture: 捕まえているウィンドウ (Windows 実機 guest/capture.golden)。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::windows::Windows;

/// GetCapture の状態。
pub struct View {
    /// 捕まえているウィンドウ。
    pub capture: Option<Hwnd>,
}

/// `GetCapture`。
///
/// # Errors
///
/// 失敗しない。
///
/// # 契約
/// - 後: 捕まえているウィンドウ (無ければ NULL) @test(the_captured_window_is_answered) @test(sake::translated guest::capture::the_translated_run_matches_windows)
pub fn get_capture(view: View, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(view.capture.map(|hwnd| hwnd.0).absent(Absent::Unset, 0)))
}

/// 捕まえを替える関数の状態。
pub struct Capturing<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 捕まえているウィンドウ。
    pub capture: &'a mut Option<Hwnd>,
    /// 呼んだスレッド。
    pub thread: ThreadId,
}

/// 捕まえを替えた後に DLL がすること: カーソルの位置の `WM_MOUSEMOVE` を積み、`lost` があれば `WM_CAPTURECHANGED` を送る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recaptured {
    /// 捕まえを失ったウィンドウ。
    pub lost: Option<Hwnd>,
    /// 新しく捕まえたウィンドウ。
    pub next: Option<Hwnd>,
    /// 送った後に返す値。
    pub value: u32,
}

impl Ask for Recaptured {
    type Reply = ();
}

fn number(hwnd: Option<Hwnd>) -> u32 {
    hwnd.map(|hwnd| hwnd.0).absent(Absent::Unset, 0)
}

impl Capturing<'_> {
    const fn change(self, next: Option<Hwnd>, value: u32) -> Step<Recaptured, u32> {
        let lost = std::mem::replace(self.capture, next);
        Step::Ask(Recaptured { lost, next, value }, value)
    }
}

/// `SetCapture`。
///
/// # 契約
/// - 拒む: 無いか別のスレッドのウィンドウ (NULL も) は止まる
/// - 後: マウスを捕まえ、前に捕まえていたウィンドウ (無ければ NULL) を返す。前のウィンドウがあれば (同じでも) `WM_CAPTURECHANGED` を送る @test(a_capture_returns_the_previous_window) @test(sake::translated guest::capture::the_translated_run_matches_windows)
pub struct SetCapture;

impl Operation for SetCapture {
    type Args = (Hwnd,);
    type State<'a> = Capturing<'a>;
    type Ask = Recaptured;
    type Next = u32;

    fn start(view: Capturing<'_>, (hwnd,): (Hwnd,)) -> Result<Step<Recaptured, u32>, Halt> {
        if view.windows.get(&hwnd).is_none_or(|window| window.thread != view.thread) {
            return Err(Halt::Refused(Case::from(User32Case::MissingOrForeignOrNullWindow)));
        }
        let previous = number(*view.capture);
        Ok(view.change(Some(hwnd), previous))
    }

    fn resume(_: Capturing<'_>, value: u32, (): ()) -> Result<Step<Recaptured, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}

/// `ReleaseCapture`。
///
/// # 契約
/// - 後: 捕まえを外して TRUE。捕まえていたウィンドウには `WM_CAPTURECHANGED` を送る。捕まえていなくても TRUE @test(a_capture_returns_the_previous_window) @test(sake::translated guest::capture::the_translated_run_matches_windows)
pub struct ReleaseCapture;

impl Operation for ReleaseCapture {
    type Args = ();
    type State<'a> = Capturing<'a>;
    type Ask = Recaptured;
    type Next = u32;

    fn start(view: Capturing<'_>, (): ()) -> Result<Step<Recaptured, u32>, Halt> {
        Ok(view.change(None, TRUE))
    }

    fn resume(_: Capturing<'_>, value: u32, (): ()) -> Result<Step<Recaptured, u32>, Halt> {
        Ok(Step::Done(Answer::new(value)))
    }
}
