//! RedrawWindow (Windows 実機 guest/redrawnow.golden・qlieconf.golden・flatsb.golden)。
//!
//! RDW_INVALIDATE は更新の領域を足し、RDW_UPDATENOW は続けて [`UpdateWindow`] と同じ順に WM_PAINT を送る。

#[cfg(test)]
mod tests;

use sake_winapi::guest::Va;
use sake_winapi::args::{Flags, Hrgn, Hwnd};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::border::Border;
use crate::cases::User32Case;
use crate::invalidate::{self, Change};
use crate::updatewindow::{Flush, GuestClasses, UpdateWindow, Updating};

/// RDW_INVALIDATE。
const INVALIDATE: u32 = 0x0001;
/// RDW_ERASE。
const ERASE: u32 = 0x0004;
/// RDW_NOCHILDREN。
const NOCHILDREN: u32 = 0x0040;
/// RDW_ALLCHILDREN。
const ALLCHILDREN: u32 = 0x0080;
/// RDW_UPDATENOW。
const UPDATENOW: u32 = 0x0100;
/// RDW_FRAME。
const FRAME: u32 = 0x0400;

/// 描き直しを求める子孫。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// WS_CLIPCHILDREN の無いウィンドウを通って届く、上に描く子孫。
    Overdrawn,
    /// 見える子孫の全て。
    All,
    /// 子孫を含まない。
    Alone,
}

/// 旗の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    /// RDW_INVALIDATE の無い RDW_UPDATENOW。
    Now,
    /// 更新の領域を足す。
    Invalidate {
        /// 子孫。
        reach: Reach,
        /// ウィンドウの背景を消すか (子孫は常に消す)。
        erase: bool,
        /// ウィンドウの枠を描き直すか。
        frame: bool,
        /// 続けて WM_PAINT を送るか。
        now: bool,
    },
}

/// 測った旗の組の読み。
///
/// # 契約
/// - 拒む: 測っていない旗、RDW_ALLCHILDREN と RDW_NOCHILDREN の両方、RDW_INVALIDATE の無い RDW_UPDATENOW (RDW_ALLCHILDREN を足しても
///   よい) の他の組は `None`
/// - 後: 旗のとおり @test(every_flag_word_is_read_or_refused)
#[must_use]
pub const fn read(flags: u32) -> Option<Redraw> {
    if flags & !(INVALIDATE | ERASE | NOCHILDREN | ALLCHILDREN | UPDATENOW | FRAME) != 0 {
        return None;
    }
    if flags & INVALIDATE == 0 {
        return if flags == UPDATENOW || flags == UPDATENOW | ALLCHILDREN { Some(Redraw::Now) } else { None };
    }
    let reach = match (flags & ALLCHILDREN != 0, flags & NOCHILDREN != 0) {
        (false, false) => Reach::Overdrawn,
        (true, false) => Reach::All,
        (false, true) => Reach::Alone,
        (true, true) => return None,
    };
    Some(Redraw::Invalidate { reach, erase: flags & ERASE != 0, frame: flags & FRAME != 0, now: flags & UPDATENOW != 0 })
}

/// RedrawWindow の借りる状態。
pub struct Redrawing<'a> {
    /// 描き直しの状態と呼んだプログラムのメモリ。
    pub view: invalidate::View<'a>,
    /// クラスの区別。
    pub classes: &'a dyn GuestClasses,
}

impl Redrawing<'_> {
    const fn updating(&mut self) -> Updating<'_> {
        Updating { windows: self.view.windows, paints: self.view.paints, classes: self.classes, thread: self.view.thread }
    }

    /// `hwnd` の子孫に描き直しの残るものがあるか。
    fn pending_below(&self, hwnd: Hwnd) -> bool {
        self.view.windows.descendants(hwnd).iter().any(|child| self.view.paints.get(*child).is_some_and(|paint| paint.update.pending()))
    }
}

fn refused() -> Halt {
    Halt::Refused(sake_core::end::Case::from(User32Case::RedrawForm))
}

/// `RedrawWindow(hwnd, rect, region, flags)`。
///
/// # 契約
/// - 拒む: 呼んだスレッドのでないウィンドウ、領域、[`read`] の拒む旗、更新の残るウィンドウへの RDW_INVALIDATE の無い呼び出し、
///   子孫に描き直しが残るときの RDW_NOCHILDREN と RDW_UPDATENOW なら `End`
/// - 後: 隠れたウィンドウは何も変えず TRUE。RDW_INVALIDATE は矩形 (0 ならクライアントの全体) をクライアントに切り詰め、[`Reach`] の
///   子孫の更新の領域にも足し、子孫は背景と枠も描き直す。RDW_UPDATENOW は続けて [`UpdateWindow`] と同じに WM_PAINT を頼む @test(sake::guests redrawnow::the_default_host_matches_windows) @test(a_hidden_window_is_not_changed)
pub struct RedrawWindow;

impl Operation for RedrawWindow {
    type Args = (Hwnd, Va, Hrgn, Flags);
    type State<'a> = Redrawing<'a>;
    type Ask = Flush;
    type Next = ();

    fn start(mut state: Redrawing<'_>, (hwnd, rect, region, flags): Self::Args) -> Result<Step<Flush, ()>, Halt> {
        state.view.own(hwnd)?;
        if region.0 != 0 {
            return Err(refused());
        }
        let given = state.view.rectangle(rect)?;
        match read(flags.0).ok_or_else(refused)? {
            Redraw::Now => {
                if state.view.paints.get(hwnd).is_some_and(|paint| paint.update.pending()) || state.pending_below(hwnd) {
                    return Err(refused());
                }
                Ok(Step::Done(Answer::new(TRUE)))
            }
            Redraw::Invalidate { reach, erase, frame, now } => {
                let windows = state.view.windows;
                let area = match given {
                    Some(area) => area,
                    None => invalidate::client_area(windows, hwnd).map_err(Halt::Broken)?,
                };
                let reached = match reach {
                    Reach::Overdrawn => windows.overdrawn(hwnd),
                    Reach::All => windows.visible_descendants(hwnd),
                    Reach::Alone => Vec::new(),
                };
                invalidate::change_reaching(windows, state.view.paints, hwnd, &[area], Change::Add { erase }, &reached).map_err(Halt::Broken)?;
                if frame && windows.shown(hwnd) && let Some(paint) = state.view.paints.get_mut(hwnd) {
                    paint.border = Border::Unpainted;
                }
                if !now {
                    return Ok(Step::Done(Answer::new(TRUE)));
                }
                if reach == Reach::Alone && state.pending_below(hwnd) {
                    return Err(refused());
                }
                UpdateWindow::start(state.updating(), (hwnd,))
            }
        }
    }

    fn resume(mut state: Redrawing<'_>, (): (), (): ()) -> Result<Step<Flush, ()>, Halt> {
        UpdateWindow::resume(state.updating(), (), ())
    }
}
