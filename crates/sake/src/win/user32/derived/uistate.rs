//! UI の状態 (フォーカスの点線と下線を隠すか) のメッセージの DefWindowProcA の既定の処理。
//!
//! Windows 実機 (guest/stdctl.golden): 作ったばかりのボタンは親へ WM_QUERYUISTATE を、自分へ WM_CHANGEUISTATE (UIS_INITIALIZE) を送る。
//! 状態を変える WM_CHANGEUISTATE は、子なら UIS_SET の形で親へ、トップレベルなら WM_UPDATEUISTATE の形で自分へ送られ、
//! WM_UPDATEUISTATE は自分の状態を替えてから子へ順に送られる。もう同じ状態なら何も送らない。子は作られるときに親の状態を受け継ぐ。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::seq::{self, Done, Send, Step};
use super::super::{Family, Hwnd};

/// WM_CHANGEUISTATE。
pub(in crate::win::user32) const WM_CHANGEUISTATE: u32 = 0x0127;
/// WM_UPDATEUISTATE。
pub(in crate::win::user32) const WM_UPDATEUISTATE: u32 = 0x0128;
/// WM_QUERYUISTATE。
pub(in crate::win::user32) const WM_QUERYUISTATE: u32 = 0x0129;
/// UIS_INITIALIZE (WM_CHANGEUISTATE の wParam の下の語)。
pub(in crate::win::user32) const UIS_INITIALIZE: u32 = 3;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL を UIS_SET で立てる wParam。
const HIDE_ALL: u32 = 0x0003_0001;
/// UISF_HIDEFOCUS | UISF_HIDEACCEL。
const HIDDEN: u32 = 3;
const API: &str = "DefWindowProcA";

/// WM_QUERYUISTATE の答え。
///
/// # 契約
/// - 後: 隠していれば UISF_HIDEFOCUS | UISF_HIDEACCEL、他は 0 @kani(user_ui_state_word)
///
/// 篩型で絞らない: 真偽を写すだけ
#[must_use]
#[flux_rs::spec(fn(bool) -> u32)]
pub(super) const fn word(hidden: bool) -> u32 {
    if hidden { HIDDEN } else { 0 }
}

/// WM_CHANGEUISTATE の wParam が、隠れていない状態から変えるものか。
///
/// # 契約
/// - 拒む: UIS_INITIALIZE (最後の入力がキーボードでない) と、両方を立てる UIS_SET の他は `None`
/// - 後: まだ隠していなければ真 @kani(user_ui_state_change)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, bool) -> Option<bool>)]
pub(super) const fn changes(wparam: u32, hidden: bool) -> Option<bool> {
    match wparam {
        UIS_INITIALIZE | HIDE_ALL => Some(!hidden),
        _ => None,
    }
}

/// WM_QUERYUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: 無いウィンドウは内部の不変条件の違反
/// - 後: ウィンドウの状態の [`word`] @test(sake::guests stdctl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Reply, End>)]
pub(in crate::win::user32) fn query(user: &User, hwnd: Hwnd) -> Result<Reply, End> {
    Ok(Reply::Return(word(user.window(hwnd.0).ok_or(state("UI の状態を問うウィンドウが無い"))?.cues_hidden)))
}

/// WM_CHANGEUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: [`changes`] の拒む wParam、0 でない lParam、キーボードの入力の後の UIS_INITIALIZE (Windows で測っていない) なら `End`
/// - 後: 変わらないか、トップレベルへの UIS_INITIALIZE なら何も送らず 0。変わるなら、子は親へ WM_CHANGEUISTATE、トップレベルは自分へ WM_UPDATEUISTATE を、両方を立てる UIS_SET の wParam で送って 0 @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(in crate::win::user32) fn change(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("UI の状態を替えるウィンドウが無い"))?;
    let family = window.family;
    let changed = changes(wparam, window.cues_hidden).filter(|_| lparam == 0).ok_or(unsupported(API, User32Case::UnmeasuredUiState))?;
    // トップレベルへの UIS_INITIALIZE は何も送らない (Windows 実機 guest/dialog.golden・dxmenu.golden)。
    if !changed || (wparam == UIS_INITIALIZE && !matches!(family, Family::Child { .. })) {
        return Ok(Reply::Return(0));
    }
    let send = match family {
        Family::Child { parent, .. } => Send::values(parent, WM_CHANGEUISTATE, HIDE_ALL, 0),
        Family::Top | Family::Owned { .. } => Send::values(hwnd, WM_UPDATEUISTATE, HIDE_ALL, 0),
    };
    let thread = ctx.thread();
    seq::run(ctx, thread, vec![Step::Send(send)], Done::Value(0))
}

/// WM_UPDATEUISTATE の既定の処理。
///
/// # 契約
/// - 拒む: 両方を立てる UIS_SET でない wParam か、0 でない lParam なら `End`
/// - 後: ウィンドウの状態を隠すにし、子へ並びの順に同じメッセージを送って 0 @test(sake::guests stdctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [u32; 2]) -> Result<Reply, End>)]
pub(in crate::win::user32) fn update(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, [wparam, lparam]: [u32; 2]) -> Result<Reply, End> {
    if wparam != HIDE_ALL || lparam != 0 {
        return Err(unsupported(API, User32Case::UnmeasuredUiState));
    }
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("UI の状態を替えるウィンドウが無い"))?;
    window.cues_hidden = true;
    let steps = window.children.iter().map(|child| Step::Send(Send::values(*child, WM_UPDATEUISTATE, wparam, lparam))).collect();
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

#[cfg(kani)]
mod proofs {
    use super::{HIDE_ALL, UIS_INITIALIZE, changes, word};

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_ui_state_word() {
        let hidden: bool = kani::any();
        assert_eq!(word(hidden), u32::from(hidden) * 3);
    }

    #[kani::proof]
    #[kani::unwind(1)]
    fn user_ui_state_change() {
        let (wparam, hidden): (u32, bool) = (kani::any(), kani::any());
        let measured = wparam == UIS_INITIALIZE || wparam == HIDE_ALL;
        assert_eq!(changes(wparam, hidden), measured.then_some(!hidden));
    }
}
