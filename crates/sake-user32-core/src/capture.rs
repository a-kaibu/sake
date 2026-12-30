//! GetCapture: 捕まえているウィンドウ (Windows 実機 guest/capture.golden)。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Halt};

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
