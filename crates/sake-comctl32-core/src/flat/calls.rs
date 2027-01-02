//! 平らなスクロールバーの関数 (`InitializeFlatSB`・`UninitializeFlatSB`・`FlatSB_SetScrollProp`・`FlatSB_SetScrollInfo`・
//! `FlatSB_GetScrollPos`)。
//!
//! 版は実行ファイルの manifest が選ぶ。版 6 を求めなければ 5.82 で、どちらでも `FlatSB_SetScrollInfo` は user32 の SetScrollInfo と同じ。
//!
//! 版 6 (Windows 実機 guest/flatsb.golden) は平らなスクロールバーを描かず:
//! - `InitializeFlatSB` はどのウィンドウでも (NULL でも、二度目でも) 何もせず TRUE。
//! - `FlatSB_SetScrollProp` は何もせず 0 (`InitializeFlatSB` の前も後も)。
//! - `FlatSB_GetScrollPos` は user32 の GetScrollPos と同じ (guest/qlieform.golden)。
//!
//! 版 5.82 (Windows 実機 guest/flatform.golden):
//! - `InitializeFlatSB` はウィンドウの手続きを自分の手続き ([`super::proc::FlatProc`]) に差し替えて TRUE (二度目は何もせず TRUE)。NULL は
//!   ERROR_INVALID_WINDOW_HANDLE で 0。
//! - 差し替えた手続きは、`FlatSB_SetScrollInfo` を一度呼んだ後 (guest/formmenu.golden)、wParam 1 の `WM_NCCALCSIZE` を元の手続きへ渡した後、
//!   新しいウィンドウの長方形の wParam 0 の `WM_NCCALCSIZE` をもう一度渡し、その答えをクライアントの長方形にする。他のメッセージはそのまま
//!   元の手続きへ渡す。
//! - `FlatSB_SetScrollProp` は差し替えたウィンドウなら TRUE、他は 0。範囲の無いスクロールバーでは何も起きない。
//! - `FlatSB_GetScrollPos` は位置を返し、範囲を置いていなくても最後のエラーを変えない。

use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::args::{Bool32, Hwnd, ScrollBar};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Init, Installed, Props, Uninit, initialize, uninitialize};
use crate::cases::Comctl32Case;

mod delegate;
mod prop;
mod scroll;
#[cfg(test)]
mod tests;

pub use delegate::{Call, Delegated, EnableScrollBar, GetScrollInfo, GetScrollRange, ScrollCall, SetScrollPos, SetScrollRange, ShowScrollBar};
pub use prop::{GetScrollProp, Reading};
pub use scroll::{GetScrollPos, Positioning, Propping, SetScrollInfo, SetScrollProp};

/// Win32 の TRUE。
const TRUE: u32 = 1;
/// 版 5.82 の `UninitializeFlatSB` の `S_FALSE`。
const S_FALSE: u32 = 1;
/// `WS_VSCROLL` と `WS_HSCROLL`。
const SCROLL_STYLES: u32 = 0x0030_0000;

/// 版 5.82 の `InitializeFlatSB` が手続きを差し替えたウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Flat {
    /// 元の手続き。
    pub old: u32,
    /// `FlatSB_SetScrollProp` か `FlatSB_SetScrollInfo` を呼んだか。呼ぶまでの手続きは `WM_NCCALCSIZE` もそのまま渡す (Windows 実機
    /// guest/formmenu.golden)。
    pub adjusted: bool,
    /// `UninitializeFlatSB` で解いていないか (アプリの手続きの下に残る間は偽)。
    pub active: bool,
    /// `FlatSB_SetScrollProp` で置いた性質。
    pub props: Props,
}

/// 平らなスクロールバーの関数の借りるもの。
pub struct Flats<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// 手続きを差し替えたウィンドウ。
    pub windows: &'a mut BTreeMap<Hwnd, Flat>,
}

impl Flats<'_> {
    fn installed(&self, hwnd: Hwnd) -> Option<Installed> {
        self.windows.get(&hwnd).map(|flat| Installed { active: flat.active, adjusted: flat.adjusted })
    }

    fn adjust(&mut self, hwnd: Hwnd) {
        if let Some(flat) = self.windows.get_mut(&hwnd).filter(|flat| flat.active) {
            flat.adjusted = true;
        }
    }
}

/// `SetScrollInfo` の引数。
pub type ScrollInfo = (Hwnd, ScrollBar, Va, Bool32);

/// 平らなスクロールバーの関数の頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 実行ファイルの manifest がコモンコントロール版 6 を求めるか。答えは [`Told::Version6`]。
    Version6,
    /// ウィンドウの様式と、無いウィンドウの最後のエラー。答えは [`Told::Probe`]。
    Probe(Hwnd),
    /// ウィンドウの手続きを平らなスクロールバーの手続きに差し替える。答えは [`Told::Old`]。
    Replace(Hwnd),
    /// 手続きが平らなスクロールバーの手続きのままなら `old` に戻す。答えは [`Told::Restored`]。
    Restore {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 元の手続き。
        old: u32,
    },
    /// この関数の答えを user32 の `SetScrollInfo` にする。
    SetScrollInfo(ScrollInfo),
    /// この関数の答えを user32 の `GetScrollPos` にする。
    ScrollPos((Hwnd, ScrollBar)),
    /// この関数の答えを user32 の関数にする。
    Scroll(ScrollCall),
    /// ゲストの手続きを呼ぶ。答えは [`Told::Returned`]。
    Call(Invoke),
}

/// ウィンドウを調べた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// ウィンドウがある。
    Window {
        /// 様式。
        style: u32,
    },
    /// 無い。値は実機の最後のエラー。
    Absent(WinError),
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// 版 6 を求めるか。
    Version6(bool),
    /// ウィンドウを調べた答え。
    Probe(Probe),
    /// 差し替える前の手続き (ウィンドウが無ければ `None`)。
    Old(Option<u32>),
    /// 戻したかウィンドウが無いか。
    Restored(bool),
    /// ゲストの手続きの戻り。
    Returned(Returned),
}

impl Ask for Request {
    type Reply = Told;
}

/// 頼みと違う答えが届いた。
pub(super) const fn mismatched() -> Halt {
    Halt::Broken(sake_core::end::Broken::State("平らなスクロールバーの頼みと違う答えが届いた"))
}

/// `InitializeFlatSB` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Initializing {
    /// 版を尋ねた。
    Version(Hwnd),
    /// ウィンドウを調べた。
    Probed(Hwnd),
    /// 手続きを差し替えた。
    Replaced(Hwnd),
}

/// `InitializeFlatSB(ウィンドウ)`。版 6 は何もせず TRUE。版 5.82 は [`initialize`] の通り手続きを差し替えて TRUE。無いウィンドウは
/// `ERROR_INVALID_WINDOW_HANDLE` で 0。スクロールバーの様式のあるウィンドウは扱わない (実機は枠を計算し直す、docs/measured/comctl32.md)。
pub struct InitializeFlatSb;

impl Operation for InitializeFlatSb {
    type Args = (Hwnd,);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Initializing;

    fn start(_: Flats<'_>, (hwnd,): (Hwnd,)) -> Result<Step<Request, Initializing>, Halt> {
        Ok(Step::Ask(Request::Version6, Initializing::Version(hwnd)))
    }

    fn resume(state: Flats<'_>, next: Initializing, reply: Told) -> Result<Step<Request, Initializing>, Halt> {
        match (next, reply) {
            (Initializing::Version(_), Told::Version6(true)) => Ok(Step::Done(Answer::new(TRUE))),
            (Initializing::Version(hwnd), Told::Version6(false)) => Ok(Step::Ask(Request::Probe(hwnd), Initializing::Probed(hwnd))),
            (Initializing::Probed(_), Told::Probe(Probe::Absent(error))) => Ok(Step::Done(Answer::fail(error, 0))),
            (Initializing::Probed(hwnd), Told::Probe(Probe::Window { style })) => {
                if style & SCROLL_STYLES != 0 {
                    return Err(Halt::Refused(Comctl32Case::FlatScrollStyles.into()));
                }
                match initialize(state.installed(hwnd)) {
                    Init::Nothing => {}
                    Init::Replace => return Ok(Step::Ask(Request::Replace(hwnd), Initializing::Replaced(hwnd))),
                    Init::Reactivate => {
                        if let Some(flat) = state.windows.get_mut(&hwnd) {
                            flat.active = true;
                        }
                    }
                }
                Ok(Step::Done(Answer::new(TRUE)))
            }
            (Initializing::Replaced(hwnd), Told::Old(old)) => {
                if let Some(old) = old {
                    state.windows.insert(hwnd, Flat { old, adjusted: false, active: true, props: Props::INITIAL });
                }
                Ok(Step::Done(Answer::new(TRUE)))
            }
            (Initializing::Version(_) | Initializing::Probed(_) | Initializing::Replaced(_), _) => Err(mismatched()),
        }
    }
}

/// `UninitializeFlatSB` の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Uninitializing {
    /// 版を尋ねた。
    Version(Hwnd),
    /// 手続きを戻そうとした。
    Restored(Hwnd),
}

/// `UninitializeFlatSB(ウィンドウ)`。版 6 は何もせず `S_OK`。版 5.82 は [`uninitialize`] の通り解いて `S_FALSE` (アプリが上に差し替えた手続きは
/// そのまま残して下の手続きを止める)。最後のエラーは変えない。
pub struct UninitializeFlatSb;

impl Operation for UninitializeFlatSb {
    type Args = (Hwnd,);
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = Uninitializing;

    fn start(_: Flats<'_>, (hwnd,): (Hwnd,)) -> Result<Step<Request, Uninitializing>, Halt> {
        Ok(Step::Ask(Request::Version6, Uninitializing::Version(hwnd)))
    }

    fn resume(state: Flats<'_>, next: Uninitializing, reply: Told) -> Result<Step<Request, Uninitializing>, Halt> {
        match (next, reply) {
            (Uninitializing::Version(_), Told::Version6(true)) => Ok(Step::Done(Answer::new(0))),
            (Uninitializing::Version(hwnd), Told::Version6(false)) => {
                let what = uninitialize(state.installed(hwnd)).ok_or(Halt::Refused(Comctl32Case::FlatAdjustedRelease.into()))?;
                match state.windows.get(&hwnd) {
                    Some(flat) if what == Uninit::Release => Ok(Step::Ask(Request::Restore { hwnd, old: flat.old }, Uninitializing::Restored(hwnd))),
                    Some(_) | None => Ok(Step::Done(Answer::new(S_FALSE))),
                }
            }
            (Uninitializing::Restored(hwnd), Told::Restored(restored)) => {
                if restored {
                    state.windows.remove(&hwnd);
                } else if let Some(flat) = state.windows.get_mut(&hwnd) {
                    flat.active = false;
                }
                Ok(Step::Done(Answer::new(S_FALSE)))
            }
            (Uninitializing::Version(_) | Uninitializing::Restored(_), _) => Err(mismatched()),
        }
    }
}
