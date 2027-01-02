//! EndPaint (Windows 実機 guest/endstray.golden・owndc.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::Case;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::portable::PaintStructAt;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::windows::Windows;

/// まだ返していない DC の、呼んだウィンドウから見た持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// 別のウィンドウの DC。
    Other,
    /// このウィンドウの BeginPaint か GetDC の DC。
    Temporary,
    /// このウィンドウの使い続ける DC (CS_OWNDC・CS_CLASSDC)。
    Kept,
}

/// 渡した DC の覚え。
pub trait PaintDcs {
    /// まだ返していない `dc` の、ウィンドウ `hwnd` から見た持ち方。渡していなければ `None`。
    fn held(&self, dc: u32, hwnd: Hwnd) -> Option<Held>;
    /// `dc` が `hwnd` の最後に返した DC か。
    fn released(&self, dc: u32, hwnd: Hwnd) -> bool;
}

/// EndPaint の状態。
pub struct Ending<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 渡した DC。
    pub dcs: &'a dyn PaintDcs,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// DLL への頼み。どちらも描いた面をホストへ見せる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    /// `dc` を返す。
    Release {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC。
        dc: u32,
    },
    /// 使い続ける `dc` の描ける範囲をクライアントの全体へ戻す。
    Keep {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC。
        dc: u32,
    },
}

impl Ask for Finish {
    type Reply = ();
}

/// EndPaint が PAINTSTRUCT の DC にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// 返して描いた面を見せる。
    Release,
    /// 描ける範囲を戻して描いた面を見せる (ウィンドウの持つ DC)。
    Keep,
    /// 何もせずに ERROR_DC_NOT_FOUND (NULL の DC)。
    Missing,
    /// 何もしない (もう返した DC)。
    Again,
    /// Windows で測っていない。
    Refused(User32Case),
}

/// EndPaint が PAINTSTRUCT の `dc` にすること。`held` はまだ返していない DC の持ち方。
/// `released` は EndPaint のウィンドウの最後に返した DC か。
///
/// # 契約
/// - 後: このウィンドウの BeginPaint か GetDC の DC は返し、使い続けるものは残す。NULL は `Missing`、もう返した DC は `Again`。別のウィンドウの DC と知らない値は `Refused` @test(the_end_follows_the_held_dc) @test(sake::guests endstray::the_default_host_matches_windows) @kani(user_end_paint)
#[must_use]
pub const fn ended(dc: u32, held: Option<Held>, released: bool) -> Ended {
    match held {
        None => {
            if dc == 0 {
                Ended::Missing
            } else if released {
                Ended::Again
            } else {
                Ended::Refused(User32Case::DcNotFromBeginPaint)
            }
        }
        Some(Held::Other) => Ended::Refused(User32Case::OtherWindowBeginPaintDc),
        Some(Held::Temporary) => Ended::Release,
        Some(Held::Kept) => Ended::Keep,
    }
}

/// `EndPaint(hwnd, paint)`。
///
/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでない、[`ended`] の拒む DC なら `End`。PAINTSTRUCT が読めなければ access violation
/// - 後: [`ended`] の通り。TRUE を返し、DC が NULL なら ERROR_DC_NOT_FOUND にする @test(the_asked_work_follows_the_dc) @test(sake::guests endstray::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows)
pub struct EndPaint;

impl Operation for EndPaint {
    type Args = (Hwnd, PaintStructAt);
    type State<'a> = Ending<'a>;
    type Ask = Finish;
    type Next = ();

    fn start(mut view: Ending<'_>, (hwnd, paint): Self::Args) -> Result<Step<Finish, ()>, Halt> {
        view.windows.owned_by_thread(hwnd, view.thread).map_err(|case: User32Case| Halt::Refused(Case::from(case)))?;
        let dc = u32::from_le_bytes(view.guest.read::<4>(paint.at())?);
        let ask = |finish| Ok(Step::Ask(finish, ()));
        match ended(dc, view.dcs.held(dc, hwnd), view.dcs.released(dc, hwnd)) {
            Ended::Release => ask(Finish::Release { hwnd, dc }),
            Ended::Keep => ask(Finish::Keep { hwnd, dc }),
            Ended::Missing => Ok(Step::Done(Answer::fail(WinError::DC_NOT_FOUND, TRUE))),
            Ended::Again => Ok(Step::Done(Answer::new(TRUE))),
            Ended::Refused(case) => Err(Halt::Refused(Case::from(case))),
        }
    }

    fn resume(_: Ending<'_>, (): (), (): ()) -> Result<Step<Finish, ()>, Halt> {
        Ok(Step::Done(Answer::new(TRUE)))
    }
}
