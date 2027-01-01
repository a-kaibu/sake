//! AdjustWindowRect と AdjustWindowRectEx。

use sake_raster::geom::Rect;
use sake_winapi::args::{Bool32, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::TRUE;

use super::{Frames, window_frame};
use crate::cases::User32Case;
use crate::spi::{Once, Preparation};
use crate::template::Styles;

/// AdjustWindowRect と AdjustWindowRectEx の借りる状態と、呼んだプログラムのメモリ。
pub struct View<'a> {
    /// GetSystemMetrics と共にする準備。
    pub once: &'a mut dyn Preparation,
    /// 実行ファイルの版の枠の幅 (4.0 より古ければ扱わない使い方)。
    pub frames: Result<Frames, User32Case>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(case.into())
}

/// RECT を読み、様式の枠だけ広げて書き戻す。
///
/// # 契約
/// - 拒む: [`window_frame`] の拒む様式と、準備の状態が分からない (測っていない user32 の関数の後) 呼び出し
/// - 後: プロセスで最初の GetSystemMetrics の準備がまだなら済ませて最後のエラーを 0 にし、長方形を枠だけ広げて TRUE。読み書きできなければ access violation @test(a_rectangle_grows_by_its_frame) @test(sake::guests onceadjust::the_default_host_matches_windows)
fn adjust(mut view: View<'_>, rect: Va, styles: Styles, menu: bool) -> Result<Answer, Halt> {
    let insets = window_frame(view.frames.map_err(refused)?, styles, menu).map_err(refused)?;
    let first = match view.once.called() {
        Once::Pending => {
            view.once.done(false);
            true
        }
        Once::Done => false,
        Once::Unknown => return Err(refused(User32Case::FirstSharedMetricsCall)),
    };
    let [left, top, right, bottom] = view.guest.words::<4>(rect)?.map(u32::cast_signed);
    let grown = insets.window(Rect { left, top, right, bottom });
    let bytes: Vec<u8> = [grown.left, grown.top, grown.right, grown.bottom].iter().flat_map(|value| value.to_le_bytes()).collect();
    view.guest.write(rect, &bytes)?;
    Ok(if first { Answer::fail(WinError::SUCCESS, TRUE) } else { Answer::new(TRUE) })
}

/// AdjustWindowRectEx。
///
/// # Errors
/// 測っていない様式か準備の状態、読み書きできない番地。
///
/// # 契約
/// - 後: 拡張の様式の枠も足して広げる @test(sake::guests onceadjustex::the_default_host_matches_windows)
pub fn adjust_window_rect_ex(view: View<'_>, (rect, style, menu, ex_style): (Va, Flags, Bool32, Flags)) -> Result<Answer, Halt> {
    adjust(view, rect, Styles { style: style.0, ex_style: ex_style.0 }, menu.0 != 0)
}

/// AdjustWindowRect。
///
/// # Errors
/// 測っていない様式か準備の状態、読み書きできない番地。
///
/// # 契約
/// - 後: 拡張の様式を 0 にした AdjustWindowRectEx と同じ @test(sake::guests onceadjust::the_default_host_matches_windows)
pub fn adjust_window_rect(view: View<'_>, (rect, style, menu): (Va, Flags, Bool32)) -> Result<Answer, Halt> {
    adjust(view, rect, Styles { style: style.0, ex_style: 0 }, menu.0 != 0)
}
