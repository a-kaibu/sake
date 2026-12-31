//! `CreateCaret`・`GetCaretPos`・`HideCaret`・`ShowCaret`。コントロールの持つキャレットとビットマップの大きさは DLL に尋ねる。
//!
//! Windows 実機の guest/caret.golden と editline.golden。

#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::args::{Extent, Hbitmap, Hwnd};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::{FALSE, TRUE};

use super::Carets;
use crate::cases::User32Case;
use crate::stray::{Strays, absent};
use crate::windows::Windows;

/// 灰色の挿入点を選ぶ hBitmap。
const GRAY: u32 = 1;

/// 挿入点の関数が借りる状態。
pub struct View<'a> {
    /// 挿入点。
    pub carets: &'a mut Carets,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだスレッドのキャレットを Edit か RICHEDIT が持っているか。
    pub controlled: bool,
    /// ウィンドウの表。
    pub windows: &'a Windows,
    /// 表に無いハンドル。
    pub strays: Strays<'a>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

impl View<'_> {
    /// 呼んだスレッドのウィンドウか。
    fn own_window(&self, hwnd: Hwnd) -> Result<(), Halt> {
        let window = self.windows.get(&hwnd).ok_or(refused(User32Case::MissingWindow))?;
        if window.thread != self.thread {
            return Err(refused(User32Case::OtherThreadsWindow));
        }
        Ok(())
    }

    /// 呼んだスレッドの挿入点がウィンドウ `hwnd` のものかの答え。
    fn held_by(&self, hwnd: Hwnd) -> Result<Answer, Halt> {
        self.own_window(hwnd)?;
        let held = self.carets.held(self.thread, hwnd).ok_or(refused(User32Case::NoCaretToHide))?;
        Ok(Answer::new(if held { TRUE } else { FALSE }))
    }

    /// 呼んだスレッドの挿入点を `hwnd` のものに作り直す。
    fn create(&mut self, hwnd: Hwnd, size: Size<u32>) -> Result<Answer, Halt> {
        if self.controlled {
            return Err(refused(User32Case::ControlCaret));
        }
        self.carets.create(self.thread, hwnd, size);
        Ok(Answer::new(TRUE))
    }
}

/// ビットマップの大きさを尋ねる。
#[derive(Clone, Copy, Debug)]
pub struct BitmapSize(pub u32);

impl Ask for BitmapSize {
    type Reply = Option<Size<u32>>;
}

/// 作る挿入点のウィンドウ。
#[derive(Clone, Copy, Debug, Save)]
pub struct Owner(Hwnd);

/// `CreateCaret`。
///
/// # 契約
/// - 拒む: NULL でない無いウィンドウ、別のスレッドのウィンドウ、ビットマップでない像、コントロールの持つキャレットは止まる
/// - 後: 呼んだスレッドの挿入点を、位置を変えずに `hwnd` のものに作り直して TRUE (大きさは像のビットマップの大きさ、像が無いか灰色なら渡した大きさ)。NULL なら前の挿入点を残して ERROR_INVALID_WINDOW_HANDLE で FALSE @test(a_caret_takes_the_asked_size) @test(sake::guests caret::the_default_host_matches_windows)
pub struct CreateCaret;

impl Operation for CreateCaret {
    type Args = (Hwnd, Hbitmap, Extent, Extent);
    type State<'a> = View<'a>;
    type Ask = BitmapSize;
    type Next = Owner;

    fn start(mut state: View<'_>, (hwnd, bitmap, cx, cy): (Hwnd, Hbitmap, Extent, Extent)) -> Result<Step<BitmapSize, Owner>, Halt> {
        if hwnd.0 == 0 {
            let error = absent(&state.strays, hwnd).map_err(refused)?;
            return Ok(Step::Done(Answer::fail(error, FALSE)));
        }
        state.own_window(hwnd)?;
        match bitmap.0 {
            0 | GRAY => Ok(Step::Done(state.create(hwnd, Size { width: cx.0.cast_unsigned(), height: cy.0.cast_unsigned() })?)),
            bitmap => Ok(Step::Ask(BitmapSize(bitmap), Owner(hwnd))),
        }
    }

    fn resume(mut state: View<'_>, Owner(hwnd): Owner, size: Option<Size<u32>>) -> Result<Step<BitmapSize, Owner>, Halt> {
        let size = size.ok_or(refused(User32Case::CaretWithoutBitmap))?;
        Ok(Step::Done(state.create(hwnd, size)?))
    }
}

/// 入力欄の持つキャレットの左上を尋ねる。
#[derive(Clone, Copy, Debug)]
pub struct ControlPosition;

impl Ask for ControlPosition {
    type Reply = Option<(i64, i64)>;
}

/// `GetCaretPos`。
///
/// # 契約
/// - 拒む: 入力欄の他のコントロールがキャレットを持つか、置いてからゲストが置き直していないときは止まる
/// - 後: 入力欄がキャレットを持てばその左上、他は呼んだスレッドの最後に置いた位置を書いて TRUE。書けなければ access violation @test(a_caret_position_is_written) @test(sake::guests caret::the_default_host_matches_windows) @test(sake::guests editline::the_default_host_matches_windows)
pub struct GetCaretPos;

impl Operation for GetCaretPos {
    type Args = (Va,);
    type State<'a> = View<'a>;
    type Ask = ControlPosition;
    type Next = Va;

    fn start(_: View<'_>, (out,): (Va,)) -> Result<Step<ControlPosition, Va>, Halt> {
        Ok(Step::Ask(ControlPosition, out))
    }

    fn resume(mut state: View<'_>, out: Va, control: Option<(i64, i64)>) -> Result<Step<ControlPosition, Va>, Halt> {
        let words = if let Some((x, y)) = control {
            let side = |side: i64| u32::try_from(side).map_err(|_| refused(User32Case::ControlCaret));
            [side(x)?, side(y)?]
        } else {
            if state.controlled {
                return Err(refused(User32Case::ControlCaret));
            }
            let at = state.carets.of(state.thread).at().ok_or(refused(User32Case::ControlCaret))?;
            [at.x.cast_unsigned(), at.y.cast_unsigned()]
        };
        state.guest.write_words(out, &words)?;
        Ok(Step::Done(Answer::new(TRUE)))
    }
}

/// 入力欄の持つキャレットを隠すか見せる。
#[derive(Clone, Copy, Debug)]
pub struct Blinking {
    /// 対象のウィンドウ。
    pub hwnd: Hwnd,
    /// 見せるなら真。
    pub show: bool,
}

impl Ask for Blinking {
    /// 入力欄がキャレットを持って扱ったか。
    type Reply = bool;
}

/// `HideCaret` と `ShowCaret` (`SHOW`)。sake は挿入点を画素に描かないので、画面は変わらない。
///
/// # 契約
/// - 拒む: 無いウィンドウか別のスレッドのウィンドウ、挿入点の無いスレッドは止まる
/// - 後: 入力欄が扱えば TRUE、他は呼んだスレッドの挿入点が `hwnd` のものなら TRUE、違えば FALSE @test(hiding_answers_by_the_owner) @test(sake::guests japan::wizlong::the_japanese_host_matches_windows)
pub struct SetCaretShown<const SHOW: bool>;

impl<const SHOW: bool> Operation for SetCaretShown<SHOW> {
    type Args = (Hwnd,);
    type State<'a> = View<'a>;
    type Ask = Blinking;
    type Next = Owner;

    fn start(_: View<'_>, (hwnd,): (Hwnd,)) -> Result<Step<Blinking, Owner>, Halt> {
        Ok(Step::Ask(Blinking { hwnd, show: SHOW }, Owner(hwnd)))
    }

    fn resume(state: View<'_>, Owner(hwnd): Owner, handled: bool) -> Result<Step<Blinking, Owner>, Halt> {
        Ok(Step::Done(if handled { Answer::new(TRUE) } else { state.held_by(hwnd)? }))
    }
}
