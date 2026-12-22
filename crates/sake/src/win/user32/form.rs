//! 持ち主つきの題名の欄のある重なるウィンドウ (Delphi のフォーム) を見せる・壊すときの、持ち主も受けるメッセージ。
//!
//! Windows 実機 (808、guest/ownedform.golden・ownedtool.golden。他に活性のウィンドウは無く、持ち主は隠れている) の
//! ShowWindow(SW_SHOWNORMAL) の順: フォームへ WM_SHOWWINDOW と WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、最後のエラーを 0 に、持ち主へ
//! 並べ替えの WM_WINDOWPOSCHANGING、フォームへ Z 順の WM_WINDOWPOSCHANGING、もう一度持ち主へ同じもの、フォームと持ち主へ
//! WM_ACTIVATEAPP、フォームへ WM_NCACTIVATE・WM_ACTIVATE・フォーカス・WM_NCPAINT・WM_ERASEBKGND・WM_WINDOWPOSCHANGED・WM_SIZE・WM_MOVE。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::api::{WM_MOVE, WM_SIZE};
use super::input::{self, OTHER_APP_THREAD, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, point_lparam};
use super::input::api::OTHER_APP_WINDOW;
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, Point};

/// WM_SHOWWINDOW・WM_NCPAINT・WM_ERASEBKGND。
const WM_SHOWWINDOW: u32 = 0x0018;
const WM_NCPAINT: u32 = 0x0085;
const WM_ERASEBKGND: u32 = 0x0014;
/// 見せる WM_WINDOWPOSCHANGING の旗 (SWP_SHOWWINDOW | SWP_NOSIZE | SWP_NOMOVE)。
const SWP_SHOW: u32 = 0x0043;
/// 持ち主を並べ替える WM_WINDOWPOSCHANGING の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。
const SWP_OWNER: u32 = 0x0013;
/// 見せ終えた WM_WINDOWPOSCHANGED の旗 (Windows 実機)。
const SWP_SHOWN: u32 = 0x1000_1847;

/// 隠れた持ち主 `owner` のある、隠れたフォーム `form` を ShowWindow(SW_SHOWNORMAL) で見せる。
///
/// # 契約
/// - 拒む: メニューのあるフォーム、WM_SIZE と WM_MOVE を送った後のフォーム、見える持ち主、前面を取れないとき、[`super::group::active_root`] の拒む活性のウィンドウがあるとき (Windows で測っていない) なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: 活性のウィンドウが無ければ上の順の、同じ組の一番上の持ち主が活性なら [`from_root_steps`] の列を始めて 0 (前は隠れていた) を返す @test(sake::guests wizshow::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests ownedtool::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — WM_SIZE と WM_MOVE を送ったことにした後で列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, User>, form: Hwnd, owner: Hwnd) -> Result<Reply, End> {
    const API: &str = "ShowWindow";
    let thread = ctx.thread();
    if ctx.dll().window(owner.0).ok_or(state("持ち主が無い"))?.visible {
        return Err(unsupported(API, User32Case::ShowOwnedByVisible));
    }
    if !ctx.dll().desktop.activation.focused() {
        return Err(unsupported(API, User32Case::ShowFramedForegroundElsewhere));
    }
    let active = super::group::active_root(ctx, form).map_err(|case| unsupported(API, case))?;
    let window = ctx.dll_mut().windows.get_mut(&form).ok_or(state("見せるウィンドウが無い"))?;
    if window.menu.is_some() || !window.size_pending {
        return Err(unsupported(API, User32Case::ShowOwnedOtherForm));
    }
    window.size_pending = false;
    let client = window.client;
    let (width, height) = client.size();
    let values = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, message, wparam, lparam));
    let mut steps = vec![values(form, WM_SHOWWINDOW, 1, 0)];
    let after = match active {
        Some(active) => {
            steps.extend(from_root_steps(ctx.dll(), form, owner, active));
            owner.0
        }
        None => {
            steps.extend(from_nothing_steps(form, owner));
            OTHER_APP_WINDOW
        }
    };
    let shown = Param::Placed { hwnd: form, after, flags: SWP_SHOWN };
    steps.extend([
        Step::Send(Send { hwnd: form, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: shown, check: Check::Nothing }),
        Step::Effect(Effect::Arranged),
        values(form, WM_SIZE, super::defproc::SIZE_RESTORED, (height & 0xFFFF) << 16 | (width & 0xFFFF)),
        values(form, WM_MOVE, 0, point_lparam(Point { x: client.left, y: client.top })),
    ]);
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// 同じ組の一番上の持ち主 `active` が前面でない活性のウィンドウのとき、フォームを見せて活性にする段 (WM_SHOWWINDOW の後から、枠と背景を
/// 描くまで。Windows 実機 guest/wizshow.golden の show)。後ろの窓は隠れた持ち主 `owner` で、最後のエラーは変えない。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING (SWP_SHOWWINDOW)、見せる、活性の移り、フォームと見える子孫の WM_NCPAINT と WM_ERASEBKGND の段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd, Hwnd) -> Vec<Step>)]
fn from_root_steps(user: &User, form: Hwnd, owner: Hwnd, active: Hwnd) -> Vec<Step> {
    use super::group::{paint_steps, positioning, take_steps, yield_steps};
    let mut steps = vec![positioning(form, owner.0, SWP_SHOW), Step::Effect(Effect::ShowFamily(form))];
    steps.extend(yield_steps(active, form));
    steps.push(positioning(form, owner.0, input::SWP_ZORDER));
    steps.extend(take_steps(active, form));
    steps.extend(paint_steps(user, form));
    steps
}

/// 活性のウィンドウが無いとき、フォームを見せて前面にする段 (WM_SHOWWINDOW の後から、枠と背景を描くまで。Windows 実機
/// guest/ownedform.golden)。
///
/// # 契約
/// - 後: このファイルの頭の順の段 @test(sake::guests ownedform::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> Vec<Step>)]
fn from_nothing_steps(form: Hwnd, owner: Hwnd) -> Vec<Step> {
    let pos = |hwnd, flags| super::group::positioning(hwnd, OTHER_APP_WINDOW, flags);
    let values = |hwnd, message, wparam, lparam| Step::Send(Send::values(hwnd, message, wparam, lparam));
    vec![
        pos(form, SWP_SHOW),
        Step::Succeed,
        pos(owner, SWP_OWNER),
        Step::Effect(Effect::Show(form)),
        pos(form, input::SWP_ZORDER),
        pos(owner, SWP_OWNER),
        Step::Effect(Effect::Activate(form)),
        values(form, WM_ACTIVATEAPP, 1, OTHER_APP_THREAD),
        values(owner, WM_ACTIVATEAPP, 1, OTHER_APP_THREAD),
        values(form, WM_NCACTIVATE, 1, 0),
        values(form, WM_ACTIVATE, 1, 0),
        Step::FocusBeforePaint(form),
        Step::Send(Send { hwnd: form, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(form) }),
        Step::Send(Send { hwnd: form, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(form) }),
    ]
}

/// 活性のフォーム `form` を非活性にする段: [`input::deactivation_steps`] の、フォームへの WM_ACTIVATEAPP の次に、持ち主 `owner` へも
/// WM_ACTIVATEAPP を送る (Windows 実機 guest/ownedform.golden の destroy.form)。
///
/// # 契約
/// - 後: 上の段 @test(sake::guests ownedform::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> Vec<Step>)]
pub(super) fn deactivation_steps(form: Hwnd, owner: Hwnd) -> Vec<Step> {
    let mut steps = Vec::new();
    for step in input::deactivation_steps(form, OTHER_APP_THREAD) {
        steps.push(step);
        if step == Step::Send(Send::values(form, WM_ACTIVATEAPP, 0, OTHER_APP_THREAD)) {
            steps.push(Step::Send(Send::values(owner, WM_ACTIVATEAPP, 0, OTHER_APP_THREAD)));
        }
    }
    steps
}
