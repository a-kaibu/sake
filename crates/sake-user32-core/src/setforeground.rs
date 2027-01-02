//! SetForegroundWindow (Windows 実機 guest/dlgstart.golden・sdlwindow.golden・unitywin.golden・flashmore.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use kome::ThreadId;
use sake_core::end::{Broken, Case};
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::User32Case;
use crate::window::DESKTOP;
use crate::windows::Windows;

/// TRUE。
const TRUE: u32 = 1;

/// 題名の欄のある重なるウィンドウかの区別。
pub trait PlainWindows {
    /// `hwnd` が題名の欄があり、ポップアップでも子でもなく、メニューの行の無いウィンドウか。
    fn plainly_captioned(&self, hwnd: Hwnd) -> bool;
}

/// ホストのフォーカス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostFocus {
    /// このアプリが持つ。
    Held,
    /// 他のアプリが持つ。
    Lost,
}

/// 活性のウィンドウの前後。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    /// 前面。
    Front,
    /// 他のアプリの後ろ。
    Behind,
}

/// 活性のウィンドウの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Activity {
    /// ホストのフォーカス。
    pub focus: HostFocus,
    /// 活性のウィンドウの前後。
    pub rank: Rank,
    /// 活性のウィンドウ。
    pub active: Option<Hwnd>,
}

/// SetForegroundWindow の状態。
pub struct Fronting<'a> {
    /// ウィンドウ。
    pub windows: &'a Windows,
    /// 題名の欄の区別。
    pub plain: &'a dyn PlainWindows,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 活性のウィンドウ。
    pub activity: Activity,
}

/// 呼んだスレッドのウィンドウを前面にする形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bring {
    /// もう活性で前面: 何も送らない。
    Already,
    /// 活性だが前面でない: 前面にする列だけ。
    Foreground,
    /// 別のウィンドウが活性: 活性化の列。
    Activate,
    /// 活性のウィンドウが無い: 前へ出して描いてから活性にする列。
    Claim,
}

/// DLL への頼み。どれも送る列を始めて、答えは TRUE。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raise {
    /// 前面の活性のウィンドウ `active` を非活性にする。
    Desktop {
        /// 活性のウィンドウ。
        active: Hwnd,
    },
    /// 別のスレッド `owner` のウィンドウを前面にする。
    Across {
        /// ウィンドウの持ち主のスレッド。
        owner: ThreadId,
        /// ウィンドウ。
        hwnd: Hwnd,
    },
    /// 呼んだスレッドのウィンドウを `how` の形で前面にする。
    Bring {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 形 ([`Bring::Already`] は頼まない)。
        how: Bring,
    },
}

impl Ask for Raise {
    type Reply = ();
}

/// ウィンドウが見えるか `visible`、活性のウィンドウの状態 `activity` から、`hwnd` を前面にする形。
///
/// # 契約
/// - 拒む: 前面でない隠れたウィンドウ、他のアプリが前面、の順に見た最初の違い @kani(user_foreground_bring)
/// - 後: `hwnd` が活性なら前面かどうかで [`Bring::Already`] か [`Bring::Foreground`]、他が活性なら [`Bring::Activate`]、活性のウィンドウが無ければ [`Bring::Claim`] @test(every_combination_of_the_state_has_one_form) @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows) @kani(user_foreground_bring)
pub const fn bring_case(visibility: Visibility, activity: Activity, hwnd: Hwnd) -> Result<Bring, User32Case> {
    let active_self = matches!(activity.active, Some(active) if active.0 == hwnd.0);
    // もう前面なら、隠れていても何も送らない (guest/dlgstart.golden)。
    let front = active_self && matches!(activity.rank, Rank::Front);
    if matches!(visibility, Visibility::Hidden) && !front {
        return Err(User32Case::HiddenWindow);
    }
    if matches!(activity.focus, HostFocus::Lost) {
        return Err(User32Case::ForegroundElsewhere);
    }
    match activity.active {
        None => Ok(Bring::Claim),
        Some(_) if !active_self => Ok(Bring::Activate),
        Some(_) if matches!(activity.rank, Rank::Behind) => Ok(Bring::Foreground),
        Some(_) => Ok(Bring::Already),
    }
}

/// ウィンドウが見えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// 見える。
    Visible,
    /// 隠れている。
    Hidden,
}

/// `SetForegroundWindow(hWnd)`。
///
/// # 契約
/// - 拒む: 無いウィンドウ、前面でない隠れたウィンドウ、他のアプリが前面のとき、活性のウィンドウが無くて題名の欄のある重なるウィンドウでないかメニューのあるときなら `End`
/// - 後: もう前面なら (隠れていても) TRUE。前面の活性のウィンドウがあるときのデスクトップと、他の呼び方は DLL の列を始めて TRUE、活性のウィンドウの無いデスクトップは何も送らず TRUE @test(the_desktop_deactivates_only_a_front_window) @test(sake::guests dlgstart::the_default_host_matches_windows) @test(sake::guests unitywin::the_default_host_matches_windows) @test(sake::guests flashmore::the_default_host_matches_windows)
pub struct SetForegroundWindow;

impl Operation for SetForegroundWindow {
    type Args = (Hwnd,);
    type State<'a> = Fronting<'a>;
    type Ask = Raise;
    type Next = ();

    fn start(view: Fronting<'_>, (hwnd,): Self::Args) -> Result<Step<Raise, ()>, Halt> {
        let refused = |case: User32Case| Halt::Refused(Case::from(case));
        if hwnd.0 == DESKTOP {
            let front = view.activity.focus == HostFocus::Held && view.activity.rank == Rank::Front;
            return Ok(match view.activity.active.filter(|_| front) {
                Some(active) => Step::Ask(Raise::Desktop { active }, ()),
                None => Step::Done(Answer::new(TRUE)),
            });
        }
        let window = view.windows.get(&hwnd).ok_or(refused(User32Case::MissingWindow))?;
        if window.thread != view.thread {
            return Ok(Step::Ask(Raise::Across { owner: window.thread, hwnd }, ()));
        }
        let visibility = if window.visible() { Visibility::Visible } else { Visibility::Hidden };
        let how = bring_case(visibility, view.activity, hwnd).map_err(refused)?;
        if how == Bring::Already {
            return Ok(Step::Done(Answer::new(TRUE)));
        }
        if how == Bring::Claim && !view.plain.plainly_captioned(hwnd) {
            return Err(refused(User32Case::NoActiveWindow));
        }
        Ok(Step::Ask(Raise::Bring { hwnd, how }, ()))
    }

    fn resume(_: Fronting<'_>, (): (), (): ()) -> Result<Step<Raise, ()>, Halt> {
        Err(Halt::Broken(Broken::State("SetForegroundWindow は頼みから戻らない")))
    }
}
