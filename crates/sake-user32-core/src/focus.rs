//! スレッドのキーボードのフォーカスと、移すときにウィンドウが受ける知らせの順。
//!
//! フォーカスを得るウィンドウには WM_IME_SETCONTEXT と WM_SETFOCUS が要るので、[`Focus`] にウィンドウを入れられるのは [`gain`] だけで、
//! [`gain`] は送る知らせの列を返す。知らせをメッセージにするのは `sake-user32` である。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::{Answer, Halt};

use crate::marks::WindowMarks;

/// スレッドのフォーカスを見せる状態。
pub trait Focused {
    /// スレッド `thread` のフォーカスのあるウィンドウ。
    fn focus(&self, thread: kome::ThreadId) -> Option<Hwnd>;
}

/// スレッドのキーボードのフォーカス。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Focus(Option<Hwnd>);

impl Focus {
    /// `hwnd` が持つフォーカス (列の性質の試験が、移りを辿らずに置く)。
    #[cfg(test)]
    pub(crate) const fn of(hwnd: Hwnd) -> Self {
        Self(Some(hwnd))
    }

    /// フォーカスのあるウィンドウ。
    ///
    /// # 契約
    /// - 後: 持つウィンドウ。無ければ `None` @test(the_focus_follows_a_single_slot)
    #[must_use]
    pub const fn hwnd(self) -> Option<Hwnd> {
        self.0
    }

    /// 知らせを送らずにフォーカスを外し (壊したウィンドウと、送り終えたウィンドウ)、持っていたウィンドウを返す。
    ///
    /// # 契約
    /// - 後: フォーカスは無い。返すのは前のウィンドウ @test(the_focus_follows_a_single_slot)
    pub const fn take(&mut self) -> Option<Hwnd> {
        self.0.take()
    }
}

/// フォーカスの移りで、順に行う一手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// 最後のエラーを 0 にする。
    Succeed,
    /// 最後のエラーを ERROR_INVALID_HANDLE にする。
    InvalidHandle,
    /// 最後のエラーを ERROR_INVALID_PARAMETER にする。
    InvalidParameter,
    /// `from` に WM_KILLFOCUS を送る (wParam は `next`)。
    Kill {
        /// 失うウィンドウ。
        from: Hwnd,
        /// WM_KILLFOCUS の wParam。
        next: u32,
    },
    /// `at` に WM_IME_SETCONTEXT (ISC_SHOWUIALL) を送る。
    Context {
        /// 受けるウィンドウ。
        at: Hwnd,
        /// 得るなら真 (wParam 1)。
        gained: bool,
    },
    /// 開いていた入力文脈の状態の窓を、得たウィンドウが開いたことにする。
    KeepStatus(Hwnd),
    /// 受け継いだ入力欄なら、元の手続きの問いをする。
    Ask(Hwnd),
    /// `at` に WM_SETFOCUS を送る (wParam は `previous`)。
    Set {
        /// 得るウィンドウ。
        at: Hwnd,
        /// WM_SETFOCUS の wParam。
        previous: u32,
    },
}

/// [`gain`] の移す先と、その時の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gain {
    /// 得るウィンドウ。
    pub to: Hwnd,
    /// このアプリが他のアプリの後ろにいるか。
    pub behind: bool,
    /// 得るウィンドウが imm32 で入力文脈を外されたか。
    pub to_detached: bool,
    /// いまフォーカスのあるウィンドウが入力文脈を外されたか。
    pub from_detached: bool,
    /// いまフォーカスのあるウィンドウが、輪の終わったプロパティシートの中にあるか。
    pub from_ended_sheet: bool,
    /// 得るウィンドウは見えるか (WS_VISIBLE)。
    pub shown: bool,
    /// フォーカスの無いところから移すときの WM_SETFOCUS の wParam (やりとりの相手の番号)。
    pub partner: u32,
}

/// [`gain`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gained {
    /// もう得るウィンドウにあった。
    Kept,
    /// 別のウィンドウから移した。
    Moved(Vec<Notice>),
    /// フォーカスの無いところから得た (入力の始まりの準備は呼ぶ側がする)。
    First(Vec<Notice>),
}

/// フォーカスを移せない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 入力文脈を外したウィンドウが関わる (Windows で測っていない)。
    Detached,
    /// このアプリが他のアプリの後ろにいる (Windows で測っていない)。
    Behind,
}

/// フォーカスを [`Gain::to`] へ移し、入力文脈の状態の窓の印を `marks` に写して、知らせの列を返す。
///
/// 前のウィンドウがあれば WM_KILLFOCUS と WM_IME_SETCONTEXT (最後のエラーは、このアプリが前面なら WM_KILLFOCUS の前、他のアプリが前面なら後に
/// 0 にする。guest/childnest.ja-golden・dlgspy.golden と childnest.golden・ctlpaint.golden)、次のウィンドウへ WM_IME_SETCONTEXT と、受け継いだ
/// 入力欄の問いと、WM_SETFOCUS (guest/childnest.golden の focus.inner)。同じスレッドの中の移りは入力文脈が同じなので、状態の窓は開いたまま
/// 新しいウィンドウへ移り、失う側は閉じる知らせを送らない (guest/showactive.golden)。前のウィンドウが無ければ、見えるウィンドウは状態の窓を
/// 開き、WM_IME_SETCONTEXT と WM_SETFOCUS を送る。入力文脈を外したウィンドウは、WM_IME_SETCONTEXT の後で最後のエラーを
/// ERROR_INVALID_HANDLE にする (guest/showpopcap.golden)。
///
/// # 契約
/// - 拒む: 別のウィンドウから移すのに、どちらかが入力文脈を外していれば [`Refused::Detached`] で何も変えない
/// - 後: フォーカスは `to`。既にそうなら [`Gained::Kept`] で何も変えない @test(a_gain_moves_the_focus_and_says_so_in_order) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests showpopcap::the_default_host_matches_windows)
pub fn gain(slot: &mut Focus, marks: &mut WindowMarks, gain: Gain) -> Result<Gained, Refused> {
    let Gain { to, behind, to_detached, from_detached, from_ended_sheet, shown, partner } = gain;
    match slot.0 {
        Some(current) if current == to => Ok(Gained::Kept),
        Some(current) => {
            if to_detached || from_detached {
                return Err(Refused::Detached);
            }
            slot.0 = Some(to);
            let open = marks.set_ime_status_open(current, false);
            marks.set_ime_status_open(to, false);
            let kill = Notice::Kill { from: current, next: to.0 };
            let mut notices = match (from_ended_sheet, behind) {
                // 終わったシートから持ち主へ移るときは、WM_KILLFOCUS が ERROR_INVALID_PARAMETER を見て、後で 0 になる
                // (guest/sheetowned.golden)。
                (true, false | true) => vec![Notice::InvalidParameter, kill, Notice::Succeed],
                (false, true) => vec![kill, Notice::Succeed],
                (false, false) => vec![Notice::Succeed, kill],
            };
            notices.extend([Notice::Context { at: current, gained: false }, Notice::Context { at: to, gained: true }]);
            // 開いていた状態の窓は、得る側の WM_IME_SETCONTEXT の後で引き継ぐ (開いた知らせは送らない)。
            notices.extend(open.then_some(Notice::KeepStatus(to)));
            notices.extend([Notice::Ask(to), Notice::Set { at: to, previous: current.0 }]);
            Ok(Gained::Moved(notices))
        }
        None => {
            slot.0 = Some(to);
            marks.set_ime_status_open(to, shown);
            let context = Notice::Context { at: to, gained: true };
            let set = Notice::Set { at: to, previous: partner };
            Ok(Gained::First(if to_detached { vec![context, Notice::InvalidHandle, set] } else { vec![context, set] }))
        }
    }
}

/// フォーカスを外し、失うウィンドウに WM_KILLFOCUS (wParam は `next`) と WM_IME_SETCONTEXT を送る列 (新しいフォーカスはこのスレッドに無い)。
///
/// # 契約
/// - 後: フォーカスは無い。前に無ければ列は空 @test(losing_the_focus_tells_only_its_holder) @test(sake::guests mcivideo::the_default_host_matches_windows)
pub fn lose(slot: &mut Focus, next: u32) -> Vec<Notice> {
    match slot.take() {
        Some(from) => vec![Notice::Kill { from, next }, Notice::Context { at: from, gained: false }],
        None => Vec::new(),
    }
}

/// フォーカスを WM_KILLFOCUS を送らずに外し、WM_IME_SETCONTEXT だけを送る列。
///
/// # 契約
/// - 後: フォーカスは無い。前に無ければ列は空 @test(losing_the_focus_tells_only_its_holder) @test(sake::guests showframed::the_default_host_matches_windows)
pub fn discard(slot: &mut Focus) -> Vec<Notice> {
    slot.take().map(|at| Notice::Context { at, gained: false }).into_iter().collect()
}

/// SetFocus(NULL): フォーカスを外して、前のウィンドウと知らせの列を返す。
///
/// フォーカスがあれば最後のエラーを 0 にして、WM_KILLFOCUS (wParam 0) と WM_IME_SETCONTEXT を送る。無ければ `None` で最後のエラーは
/// 変えない (Windows 実機 guest/nullfocus.golden)。
///
/// # 契約
/// - 拒む: フォーカスがあって、このアプリが後ろにいれば [`Refused::Behind`]、入力文脈を外したウィンドウなら [`Refused::Detached`] で何も変えない
/// - 後: フォーカスは無い @test(losing_the_focus_tells_only_its_holder) @test(sake::guests nullfocus::the_default_host_matches_windows)
pub fn release(slot: &mut Focus, behind: bool, detached: impl FnOnce(Hwnd) -> bool) -> Result<Option<(Hwnd, Vec<Notice>)>, Refused> {
    let Some(current) = slot.0 else { return Ok(None) };
    if behind {
        return Err(Refused::Behind);
    }
    if detached(current) {
        return Err(Refused::Detached);
    }
    slot.0 = None;
    Ok(Some((current, vec![Notice::Succeed, Notice::Kill { from: current, next: 0 }, Notice::Context { at: current, gained: false }])))
}

/// SetFocus の活性の移りで既に `at` にあるフォーカスを、そのウィンドウ自身から移し直す列 (Windows 実機 guest/setfocusowner.golden)。
///
/// # 契約
/// - 後: WM_KILLFOCUS、WM_IME_SETCONTEXT (失う、得る)、WM_SETFOCUS を `at` へ @test(a_gain_moves_the_focus_and_says_so_in_order) @test(sake::guests setfocusowner::the_default_host_matches_windows)
#[must_use]
pub const fn again(at: Hwnd) -> [Notice; 4] {
    [Notice::Kill { from: at, next: at.0 }, Notice::Context { at, gained: false }, Notice::Context { at, gained: true }, Notice::Set { at, previous: at.0 }]
}

/// SetFocus がフォーカスを移す道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// もうフォーカスがある。何も送らない。
    Kept,
    /// 活性のウィンドウの中で移す。
    Within,
    /// 親を辿った先のウィンドウを先に活性にする。
    Activate,
}

/// フォーカスが `current` にあり `active` が活性のとき、親を辿った先が `top` のウィンドウ `target` へフォーカスを移す道。
///
/// # 契約
/// - 後: もうフォーカスがあれば `Kept`、他は `top` が活性なら `Within`、活性でなければ `Activate` @kani(user_focus_way) @test(sake::guests hidfocus::the_default_host_matches_windows)
#[must_use]
pub fn way(current: Option<Hwnd>, active: Option<Hwnd>, target: Hwnd, top: Hwnd) -> Way {
    if current == Some(target) {
        Way::Kept
    } else if active == Some(top) {
        Way::Within
    } else {
        Way::Activate
    }
}

/// `GetFocus()`。`focus` は呼んだスレッドのフォーカス。
///
/// # 契約
/// - 後: フォーカスのウィンドウ。無ければ 0。最後のエラーは変えない @test(the_focus_follows_a_single_slot) @test(sake::guests childnest::the_default_host_matches_windows)
pub fn get_focus(focus: Focus, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(focus.hwnd().map(|hwnd| hwnd.0).absent(Absent::Unset, 0)))
}
