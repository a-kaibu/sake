//! ReleaseDC (Windows 実機 guest/endstray.golden・deskdc.golden・createdc.golden・owndc.golden・classdc.golden)。

#[cfg(test)]
mod tests;

use sake_core::end::Case;
use sake_gdi32_core::display::{Display, Release, release_answer};
use sake_winapi::args::{Hdc, Hwnd};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};
use sake_winapi::word::TRUE;

use crate::cases::User32Case;
use crate::window::DESKTOP;
use crate::windowdc::screen_window;
use crate::windows::Windows;

/// まだ返していない DC の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// GetDC と GetWindowDC。
    Get,
    /// BeginPaint。
    Paint,
    /// ウィンドウが持つ DC (CS_OWNDC)。
    Own,
    /// クラス (アトム) の分け合う DC (CS_CLASSDC)。
    Class(u16),
}

/// 渡した DC の覚え。
pub trait ReleaseDcs {
    /// まだ返していない `dc` の描く先と出どころ。渡していなければ `None`。
    fn given(&self, dc: u32) -> Option<(Hwnd, Origin)>;
    /// `dc` が `hwnd` の最後に返した DC か。
    fn released(&self, dc: u32, hwnd: Hwnd) -> bool;
}

/// ReleaseDC の状態。
pub struct Releasing<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 渡した DC。
    pub dcs: &'a dyn ReleaseDcs,
}

/// gdi32 が覚える DC の事実。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// CreateDCA の表示の装置の DC なら、その段階。
    pub display: Option<Display>,
    /// 画面の DC か。
    pub screen: bool,
}

/// DLL への頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// `dc` の [`Facts`] を答える。
    Inspect(u32),
    /// 表示の装置の DC を返した段階にする (DC は残す)。
    ReleaseDisplay(u32),
    /// 画面の DC を消す。
    Discard(u32),
    /// 使い続ける DC の描く先 `owner` の描いた面を見せる (DC は残る)。
    Present {
        /// 描く先のウィンドウ。
        owner: Hwnd,
    },
    /// 一時の DC `dc` を返して消し、`hwnd` の描いた面を見せる。
    Remove {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// DC。
        dc: u32,
    },
}

/// [`Work`] の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worked {
    /// 事実。
    Facts(Facts),
    /// 頼みを行った。
    Made,
}

impl Ask for Work {
    type Reply = Worked;
}

fn refused(case: User32Case) -> Halt {
    Halt::Refused(Case::from(case))
}

/// 返すために DLL へ頼むこと、またはそのまま返す答え。
fn decide(view: &Releasing<'_>, (hwnd, dc): (Hwnd, u32), facts: Facts) -> Result<Step<Work, ()>, Halt> {
    let ask = |work| Ok(Step::Ask(work, ()));
    if hwnd.0 == 0 && let Some(display) = facts.display {
        return match release_answer(display) {
            Release::Keep => ask(Work::ReleaseDisplay(dc)),
            Release::Fail(error) => Ok(Step::Done(Answer::fail(error, 0))),
            Release::Unmeasured => Err(refused(User32Case::ReleasedDisplayDc)),
        };
    }
    let desktop = hwnd.0 == DESKTOP;
    if screen_window(hwnd.0) && facts.screen {
        return ask(Work::Discard(dc));
    }
    if desktop && facts.display.is_some() {
        return Err(refused(User32Case::DesktopDisplayDc));
    }
    let Some((aim, origin)) = view.dcs.given(dc) else {
        return if desktop || view.dcs.released(dc, hwnd) { Ok(Step::Done(Answer::new(0))) } else { Err(refused(User32Case::DcNotFromGetDc)) };
    };
    match origin {
        Origin::Paint => Err(refused(User32Case::BeginPaintDc)),
        // 分け合う DC が別のウィンドウを指していても、同じクラスのウィンドウからなら返せて、描く先は変わらない。
        Origin::Class(atom) if view.windows.get(&hwnd).is_some_and(|window| window.atom == atom) => ask(Work::Present { owner: aim }),
        Origin::Own if aim == hwnd => ask(Work::Present { owner: aim }),
        Origin::Get if aim == hwnd => ask(Work::Remove { hwnd, dc }),
        Origin::Get | Origin::Own | Origin::Class(_) => Err(refused(User32Case::OtherWindowDc)),
    }
}

/// `ReleaseDC(hwnd, dc)`。
///
/// # 契約
/// - 拒む: GetDC で得ていない、BeginPaint の、または別のウィンドウの DC、デスクトップのウィンドウへ返す CreateDCA の DC (Windows で測っていない) なら `End`
/// - 後: CreateDCA の表示の装置の DC (hWnd が NULL) は、作ったままなら残して TRUE、消した後なら 0 と ERROR_DC_NOT_FOUND。画面の DC は消して TRUE。デスクトップのウィンドウへ知らない DC を返すか、もう返した DC は最後のエラーを変えずに 0。他は一時の DC を消して描いた面を見せ TRUE、使い続ける DC は残す @test(a_dc_is_released_by_its_origin) @test(sake::guests screen::the_default_host_matches_windows) @test(sake::guests createdc::the_default_host_matches_windows) @test(sake::guests endstray::the_default_host_matches_windows) @test(sake::guests owndc::the_default_host_matches_windows) @test(sake::guests classdc::the_default_host_matches_windows)
pub struct ReleaseDc;

impl Operation for ReleaseDc {
    type Args = (Hwnd, Hdc);
    type State<'a> = Releasing<'a>;
    type Ask = Work;
    type Next = (Hwnd, u32);

    fn start(_: Releasing<'_>, (hwnd, dc): Self::Args) -> Result<Step<Work, (Hwnd, u32)>, Halt> {
        Ok(Step::Ask(Work::Inspect(dc.0), (hwnd, dc.0)))
    }

    fn resume(view: Releasing<'_>, call: (Hwnd, u32), done: Worked) -> Result<Step<Work, (Hwnd, u32)>, Halt> {
        match done {
            Worked::Facts(facts) => Ok(match decide(&view, call, facts)? {
                Step::Ask(work, ()) => Step::Ask(work, call),
                Step::Done(answer) => Step::Done(answer),
            }),
            Worked::Made => Ok(Step::Done(Answer::new(TRUE))),
        }
    }
}
