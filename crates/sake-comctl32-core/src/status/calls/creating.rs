//! 帯を作るときと、書体を替えるとき。

use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::Va;

use super::{Bars, Creation, Facts, Function, Next, Procedure, Request, ask, done, held, lacking, refused};
use super::super::{Letters, Part, Status, height, sizegrip};
use crate::cases::Comctl32Case;
use sake_winapi::step::Step;

/// WM_NOTIFYFORMAT と NF_QUERY。
const WM_NOTIFYFORMAT: u32 = 0x0055;
const NF_QUERY: u32 = 3;

/// WM_CREATE: CREATESTRUCT の様式と文字を読む。
///
/// # 契約
/// - 拒む: 記録していない様式、長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 帯の様子を尋ねる @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn start(state: &mut Bars<'_>, hwnd: Hwnd, structure: u32) -> Procedure {
    let [_, _, _, _, _, _, _, _, style, name, _, _] = state.guest.words::<12>(Va::new(structure))?;
    let gripped = sizegrip(style).ok_or_else(|| refused(Comctl32Case::StatusStyle))?;
    let text = super::parts::units(&mut state.guest, name)?;
    ask(Request::Facts(hwnd), Next::Creating(Creation { hwnd, parent: Hwnd(0), text, gripped }))
}

/// 帯の様子が分かったので、manifest の版を尋ねる。
///
/// # 契約
/// - 拒む: 親の無い帯
/// - 後: 版の問い @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn faced(creation: Creation, facts: Option<Facts>) -> Procedure {
    let parent = facts.and_then(|facts| facts.parent).ok_or_else(lacking)?.hwnd;
    ask(Request::Version6, Next::Versioned(Creation { parent, ..creation }))
}

/// 区画一つの状態を覚えて、親に WM_NOTIFYFORMAT を送る。
///
/// # 契約
/// - 後: 状態を覚え、親の知らせが戻ったら帯を置く @test(sake::guests statusbar::the_default_host_matches_windows)
pub(super) fn keep(bars: &mut BTreeMap<u32, Status>, Creation { hwnd, parent, text, gripped }: Creation, version6: bool, font: u32, letters: Letters) -> Step<Request, Next> {
    let state = Status { parts: vec![Part { end: -1, text }], font, lent: false, version6, height: height(letters, version6), gripped };
    bars.insert(hwnd.0, state);
    Step::Ask(Request::Call(Function::Send, vec![parent.0, WM_NOTIFYFORMAT, hwnd.0, NF_QUERY]), Next::Notified(hwnd))
}

/// WM_SETFONT: 帯の書体を `font` にする。版 5.82 は帯の高さも合わせて置き直す。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: WM_GETFONT はその書体で、版 5.82 の帯はその書体の高さになる。帯が作った前の書体は消す @test(sake::guests statuspaint::the_default_host_matches_windows)
pub(super) fn refont(bars: &mut BTreeMap<u32, Status>, hwnd: Hwnd, font: u32, letters: Letters) -> Procedure {
    let bar = held(bars, hwnd)?;
    if !bar.version6 {
        bar.height = height(letters, false);
    }
    let (old, lent) = (core::mem::replace(&mut bar.font, font), core::mem::replace(&mut bar.lent, true));
    if !lent {
        return ask(Request::DeleteFont(old), Next::Refonted(hwnd));
    }
    refonted(bars, hwnd)
}

/// 前の書体を消した後。版 5.82 は帯を置き直す。
///
/// # 契約
/// - 拒む: 状態の無い帯
/// - 後: 版 6 は 0、版 5.82 は帯を置く @test(sake::guests statuspaint::the_default_host_matches_windows)
pub(super) fn refonted(bars: &mut BTreeMap<u32, Status>, hwnd: Hwnd) -> Procedure {
    if held(bars, hwnd)?.version6 { done(0) } else { ask(Request::Facts(hwnd), Next::Refonted(hwnd)) }
}
