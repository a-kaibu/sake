//! WM_INITDIALOG の後でダイアログを見せる。
//!
//! Windows 実機 (guest/dxmenu.golden は他のアプリが前面で WM_INITDIALOG の中の SetWindowPos がダイアログを活性にしたもの、
//! guest/dlgstart.golden は前面のダイアログの孫のウィンドウがフォーカスを持つもの) の順: WM_INITDIALOG が 0 でない値を返していれば
//! 最初の WS_TABSTOP の子へフォーカスを移し、
//! DM_GETDEFID、WM_CHANGEUISTATE (UIS_INITIALIZE、0)、WM_SHOWWINDOW、WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、WM_NCPAINT、
//! WM_ERASEBKGND (既定の処理が WM_CTLCOLORDLG をダイアログ自身へ送って塗る)、WM_WINDOWPOSCHANGED、ダイアログと子の WM_PAINT。
//! その後はメッセージの輪 ([`super::modal`]) に入る。

use kome::ThreadId;

use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::defproc::WM_ERASEBKGND;
use crate::win::user32::input::api::{WM_NCPAINT, WM_SHOWWINDOW};
use crate::win::user32::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::win::user32::retrieve::WM_PAINT;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, Role, family};

use super::DM_GETDEFID;
use crate::win::user32::defproc::{UIS_INITIALIZE, WM_CHANGEUISTATE};

/// WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE・SWP_NOMOVE・SWP_NOZORDER・SWP_NOACTIVATE・SWP_SHOWWINDOW)。
const SWP_SHOWING: u32 = 0x0057;
/// 見せるダイアログの WM_WINDOWPOSCHANGED の旗 ([`SWP_SHOWING`] と SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE・記録の無い 0x10000000)。
/// 前面のダイアログには、記録の無い 0x40000000 も付く。
///
/// # 契約
/// - 後: 他のアプリが前面 (`behind`) なら 0x10001857 (guest/dxmenu.golden)、前面なら 0x50001857 (guest/dlgstart.golden) @kani(user_dialog_shown_flags)
#[flux_rs::sig(fn(bool) -> u32)]
pub(super) const fn shown_flags(behind: bool) -> u32 {
    if behind { 0x1000_1857 } else { 0x5000_1857 }
}

/// ダイアログ `hwnd` の子孫のうち、ダイアログが見えれば見えるもの (親が先)。
///
/// # 契約
/// - 後: `hwnd` までの全ての親と自分が見える子孫を、[`family::descendants`] の順に並べたもの @test(sake::guests dxmenu::the_default_host_matches_windows)
fn visible_descendants(user: &User, hwnd: Hwnd) -> Vec<Hwnd> {
    let mut seen: Vec<Hwnd> = Vec::new();
    for child in family::descendants(user, hwnd) {
        let above = user.parent_of(child).is_some_and(|parent| parent == hwnd || seen.contains(&parent));
        if above && user.window(child.0).is_some_and(|window| window.visible) {
            seen.push(child);
        }
    }
    seen
}

/// ダイアログ `hwnd` を見せて、メッセージの輪に入る。
///
/// # 契約
/// - 拒む: 持ち主があるか、ダイアログが活性でないか、フォーカスが最初の WS_TABSTOP の子にもゲストの子孫にも無ければ `End` (測っていない)
/// - 後: モジュールの説明の列を始め、終われば [`super::modal::begin`] @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests dlgstart::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn start(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "DialogBoxParamA";
    let user = ctx.dll();
    if family::parent_word(user.window(hwnd.0).ok_or(crate::win::state("見せるダイアログが無い"))?.family) != 0 {
        return Err(unsupported(API, User32Case::DialogShowOwned));
    }
    if user.desktop.activation.active() != Some(hwnd) {
        return Err(unsupported(API, User32Case::DialogShowInactive));
    }
    let first = super::first_tab_stop(user, hwnd);
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus);
    let refocus = match (focus, first) {
        (focus, first) if focus == first => None,
        // WM_INITDIALOG が 0 でない値を返したら、子孫のゲストのウィンドウにあるフォーカスを最初の WS_TABSTOP の子へ移す。
        (Some(focus), Some(first))
            if super::modal(user, hwnd).is_some_and(|modal| modal.focus == Some(first))
                && family::descendants(user, hwnd).contains(&focus)
                && user.window(focus.0).is_some_and(|window| window.role == Role::Guest) =>
        {
            Some(Step::Focus(first))
        }
        (Some(_) | None, Some(_) | None) => return Err(unsupported(API, User32Case::DialogFocusElsewhere)),
    };
    let children = visible_descendants(user, hwnd);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let mut steps: Vec<Step> = refocus.into_iter().collect();
    steps.extend([
        Step::Send(Send::values(hwnd, DM_GETDEFID, 0, 0)),
        Step::Send(Send::values(hwnd, WM_CHANGEUISTATE, UIS_INITIALIZE, 0)),
        Step::Send(Send::values(hwnd, WM_SHOWWINDOW, 1, 0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: 0, rect: [0; 4], flags: SWP_SHOWING }), Check::Nothing),
        Step::Effect(Effect::ShowDialog(hwnd)),
    ]);
    steps.extend(children.iter().map(|child| Step::Effect(Effect::Expose(*child))));
    steps.push(send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing));
    steps.push(send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(hwnd)));
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: 0, flags: shown_flags(user.desktop.activation.behind()), since: None }, Check::Nothing));
    steps.push(Step::Send(Send::values(hwnd, WM_PAINT, 0, 0)));
    steps.extend(children.iter().map(|child| Step::Send(Send::values(*child, WM_PAINT, 0, 0))));
    steps.push(Step::Effect(Effect::Present(hwnd)));
    seq::run(ctx, thread, steps, Done::ModalBegin(hwnd))
}
