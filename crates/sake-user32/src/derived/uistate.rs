//! UI の状態 (フォーカスの点線と下線を隠すか) のメッセージの DefWindowProcA の既定の処理。
//!
//! 点線と下線は別々に隠す (guest/treemouse.golden の cues: 両方を隠した親へ点線だけの UIS_CLEAR を送ると下線は隠れたまま)。
//! Windows 実機 (guest/stdctl.golden): 作ったばかりのボタンは親へ WM_QUERYUISTATE を、自分へ WM_CHANGEUISTATE (UIS_INITIALIZE) を送る。
//! 状態を変える WM_CHANGEUISTATE は、子なら UIS_SET の形で親へ、トップレベルなら WM_UPDATEUISTATE の形で自分へ送られ、
//! WM_UPDATEUISTATE は自分の状態を替えてから子へ順に送られる。もう同じ状態なら何も送らない。子は作られるときに親の状態を受け継ぐ。

use crate::seq::Words;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};
use super::super::seq::{self, Done, Send, Step};
use super::super::{Family, Hwnd};
use sake_user32_core::marks::Cues;

/// WM_CHANGEUISTATE。
pub(crate) use sake_user32_core::wm::WM_CHANGEUISTATE;
/// WM_UPDATEUISTATE。
pub(crate) use sake_user32_core::wm::WM_UPDATEUISTATE;
/// WM_QUERYUISTATE。
pub(crate) use sake_user32_core::wm::WM_QUERYUISTATE;
/// UIS_INITIALIZE (WM_CHANGEUISTATE の wParam の下の語)。
pub(crate) const UIS_INITIALIZE: u32 = 3;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL を UIS_SET で立てる wParam。
const HIDE_ALL: u32 = 0x0003_0001;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL を UIS_CLEAR で下ろす wParam。
pub(super) const SHOW_ALL: u32 = 0x0003_0002;
/// UIS_CLEAR と UISF_HIDEFOCUS。
pub(super) const SHOW_FOCUS: u32 = 0x0001_0002;
const API: &str = "DefWindowProcA";

/// WM_QUERYUISTATE の答え。
///
/// # 契約
/// - 後: UISF_HIDEFOCUS と UISF_HIDEACCEL のうち隠しているもの @kani(user_ui_state_word)
#[must_use]
#[flux_rs::spec(fn(Cues) -> u32)]
pub(super) const fn word(cues: Cues) -> u32 {
    let focus = if cues.focus { 1 } else { 0 };
    let accel = if cues.accel { 2 } else { 0 };
    focus | accel
}

/// WM_CHANGEUISTATE の後の、UI の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    /// 今と同じ。
    Same,
    /// この wParam で変える。
    To(u32),
}

/// WM_CHANGEUISTATE・WM_UPDATEUISTATE の wParam を今の状態 `cues` に当てた後の状態。`keyboard` は最後の入力がキーボードか。
///
/// # 契約
/// - 拒む: UIS_INITIALIZE と、両方を立てる UIS_SET と、両方か点線だけを下ろす UIS_CLEAR の他は `None`
/// - 後: UIS_INITIALIZE は、最後の入力がキーボードなら両方を下ろし、他は立てる @kani(user_ui_state_change)
#[must_use]
#[flux_rs::spec(fn(u32, Cues, bool) -> Option<Cues>)]
pub(super) const fn applied(wparam: u32, cues: Cues, keyboard: bool) -> Option<Cues> {
    match wparam {
        UIS_INITIALIZE => Some(Cues::both(!keyboard)),
        HIDE_ALL => Some(Cues::both(true)),
        SHOW_ALL => Some(Cues::both(false)),
        SHOW_FOCUS => Some(Cues { focus: false, accel: cues.accel }),
        _ => None,
    }
}

/// WM_CHANGEUISTATE の wParam が、今の状態をどう変えるか。
///
/// # 契約
/// - 拒む: [`applied`] の拒む wParam
/// - 後: もうその状態なら `Same`。UIS_INITIALIZE はその状態を作る UIS_SET か UIS_CLEAR の形、他はその wParam @kani(user_ui_state_change)
#[must_use]
#[flux_rs::spec(fn(u32, Cues, bool) -> Option<Change>)]
pub(super) const fn changes(wparam: u32, cues: Cues, keyboard: bool) -> Option<Change> {
    let Some(after) = applied(wparam, cues, keyboard) else {
        return None;
    };
    if after.focus == cues.focus && after.accel == cues.accel {
        return Some(Change::Same);
    }
    Some(Change::To(match wparam {
        UIS_INITIALIZE if after.focus => HIDE_ALL,
        UIS_INITIALIZE => SHOW_ALL,
        other => other,
    }))
}

/// WM_QUERYUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: ウィンドウの状態の [`word`] @test(sake::guests stdctl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Reply, End>)]
pub(crate) fn query(user: &User, hwnd: Hwnd) -> Result<Reply, End> {
    user.window(hwnd.0).ok_or(state("UI の状態を問うウィンドウが無い"))?;
    Ok(Reply::Return(word(user.marks.cues(hwnd))))
}

/// WM_CHANGEUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: [`changes`] の拒む wParam、0 でない lParam なら `End`
/// - 後: 変わらないか、トップレベルへの UIS_INITIALIZE なら何も送らず 0。変わるなら、子は親へ WM_CHANGEUISTATE、トップレベルは自分へ WM_UPDATEUISTATE を、[`changes`] の wParam で送って 0 @test(sake::guests stdctl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(crate) fn change(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("UI の状態を替えるウィンドウが無い"))?;
    let family = window.family;
    let changed = changes(wparam, ctx.dll().marks.cues(hwnd), ctx.dll().desktop.keyboard_last).filter(|_| lparam == 0).ok_or(unsupported(API, User32Case::UnmeasuredUiState))?;
    // トップレベルへの UIS_INITIALIZE は何も送らない (Windows 実機 guest/dialog.golden・dxmenu.golden)。
    let change = match changed {
        Change::To(change) if wparam != UIS_INITIALIZE || matches!(family, Family::Child { .. }) => change,
        Change::Same | Change::To(_) => return Ok(Reply::Return(0)),
    };
    let send = match family {
        Family::Child { parent, .. } => Send::values(parent, Words { message: WM_CHANGEUISTATE, wparam: change, lparam: 0 }),
        Family::Top | Family::Owned { .. } => Send::values(hwnd, Words { message: WM_UPDATEUISTATE, wparam: change, lparam: 0 }),
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![Step::Send(send)], Done::Value(0))
}

/// WM_UPDATEUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: UIS_INITIALIZE か [`applied`] の拒む wParam か、0 でない lParam なら `End`
/// - 後: ウィンドウの状態を [`applied`] の状態にし、子へ並びの順に同じメッセージを送って 0 @test(sake::guests stdctl::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(crate) fn update(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let after = applied(wparam, ctx.dll().marks.cues(hwnd), false).filter(|_| lparam == 0 && wparam != UIS_INITIALIZE).ok_or(unsupported(API, User32Case::UnmeasuredUiState))?;
    let user = ctx.dll_mut();
    let window = user.windows.get_mut(hwnd).ok_or(state("UI の状態を替えるウィンドウが無い"))?;
    user.marks.set_cues(hwnd, after);
    let steps = window.children.iter().map(|child| Step::Send(Send::values(*child, Words { message: WM_UPDATEUISTATE, wparam, lparam }))).collect();
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

#[cfg(kani)]
mod proofs;
