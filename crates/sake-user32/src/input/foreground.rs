//! 前面のウィンドウの関数: SetForegroundWindow と GetForegroundWindow。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use super::api::{OTHER_APP_WINDOW, own_window, take_activation};
use super::{Focused, Place, Raise, activated_steps, SWP_ZORDER, SWP_ZORDER_CHANGED, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activation_steps, deliver, deactivation_steps, OTHER_APP_THREAD};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};

/// 呼んだスレッドのウィンドウを前面にする形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bring {
    /// もう活性で前面: 何も送らない。
    Already,
    /// 活性だが前面でない: 前面にする列だけ。
    Foreground,
    /// 別のウィンドウが活性: 活性化の列。
    Activate,
    /// 活性のウィンドウが無い: 前へ出して描いてから活性にする列。
    Claim,
}

/// 見えるか `visible`、ホストのフォーカス `focused`、活性のウィンドウ `active` とそれが前面でないか `behind` から、`hwnd` を前面にする形。
///
/// # 契約
/// - 拒む: 前面でない隠れたウィンドウ、他のアプリが前面、の順に見た最初の違い @kani(user_foreground_bring)
/// - 後: `hwnd` が活性なら前面かどうかで [`Bring::Already`] か [`Bring::Foreground`]、他が活性なら [`Bring::Activate`]、活性のウィンドウが無ければ [`Bring::Claim`] @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows) @kani(user_foreground_bring)
const fn bring_case(visible: bool, focused: bool, behind: bool, active: Option<Hwnd>, hwnd: Hwnd) -> Result<Bring, User32Case> {
    // もう前面なら、隠れていても何も送らない (guest/dlgstart.golden)。
    let front = !behind && matches!(active, Some(active) if active.0 == hwnd.0);
    if !visible && !front {
        return Err(User32Case::HiddenWindow);
    }
    if !focused {
        return Err(User32Case::ForegroundElsewhere);
    }
    match active {
        None => Ok(Bring::Claim),
        Some(active) if active.0 != hwnd.0 => Ok(Bring::Activate),
        Some(_) if behind => Ok(Bring::Foreground),
        Some(_) => Ok(Bring::Already),
    }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`crate::across::set_foreground`] の拒むもの、前面でない隠れたウィンドウ、他のアプリが前面のとき、活性のウィンドウが無くて題名の欄のある重なるウィンドウでないかメニューのあるときなら `End`
/// - 後: もう前面なら (隠れていても) TRUE @test(sake::guests dlgstart::the_default_host_matches_windows)。活性のウィンドウが無ければ [`claim_steps`] の列を始めて TRUE、最後のエラーは 0 @test(sake::guests unitywin::the_default_host_matches_windows)。他は前の活性を外し、活性化の列を始めて TRUE を返す
/// - 順序: 前の活性を外してから活性化の列を送る
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
pub(crate) fn set_foreground_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetForegroundWindow";
    if hwnd.0 == crate::desktop::DESKTOP {
        return to_desktop(ctx);
    }
    let owner = ctx.dll().window(hwnd.0).ok_or(unsupported(API, User32Case::MissingWindow))?.thread;
    if owner != at.thread {
        return crate::across::set_foreground(ctx, owner, hwnd);
    }
    let window = own_window(ctx, API, hwnd.0)?;
    let handle = hwnd;
    let activation = &ctx.dll().desktop.activation;
    match bring_case(window.visible(), activation.focused(), activation.behind(), activation.active(), handle).map_err(|case| unsupported(API, case))? {
        Bring::Foreground => return seq::run(ctx, at.thread, foreground_steps(ctx.dll(), handle), Done::Value(TRUE)),
        Bring::Already => return Ok(Reply::Return(TRUE)),
        Bring::Claim => {
            if !crate::place::fit::plainly_captioned(window, ctx.dll().bars.has(handle)) {
                return Err(unsupported(API, User32Case::NoActiveWindow));
            }
            take_activation(ctx, API, handle)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            // 次にメッセージを取り出すときに、最後のエラーが 0 になる (Windows 実機 guest/unitywin.golden の pump・unityswap.golden)。
            let (user, _, env) = ctx.parts();
            deliver(user, env, handle, vec![Step::Succeed])?;
            return seq::run(ctx, at.thread, claim_steps(handle), Done::Value(TRUE));
        }
        Bring::Activate => {}
    }
    let previous = take_activation(ctx, API, handle)?;
    let steps = activation_steps(ctx.dll(), handle, previous, Raise::Moved)?;
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// デスクトップを前面にする。前面の活性のウィンドウは非活性になる (Windows 実機 guest/flashmore.golden の background)。
///
/// # 契約
/// - 後: 前面の活性のウィンドウがあれば活性を外して非活性化の知らせを送り TRUE。無ければ何も送らず TRUE @test(sake::guests flashmore::the_default_host_matches_windows)
fn to_desktop(ctx: &mut Ctx<'_, '_, User>) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let activation = &ctx.dll().desktop.activation;
    let Some(active) = activation.active().filter(|_| activation.focused() && !activation.behind()) else { return Ok(Reply::Return(TRUE)) };
    let mut steps = vec![Step::Effect(Effect::Deactivate)];
    steps.extend(deactivation_steps(active, OTHER_APP_THREAD));
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 活性にせずに見せた、題名の欄のあるウィンドウ `hwnd` を前へ出し、活性にして前面にする段 (Windows 実機 guest/unitywin.golden:
/// Z 順の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED、WM_ACTIVATEAPP、WM_NCACTIVATE (1)、WM_ACTIVATE、
/// フォーカス)。
///
/// # 契約
/// - 後: 上の順の段 @test(sake::guests unitywin::the_default_host_matches_windows)
fn claim_steps(hwnd: Hwnd) -> Vec<Step> {
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd, message, wparam, lparam, check });
    let mut steps = activated_steps(hwnd, Place::Front, Focused::Settled).to_vec();
    // Z 順の WM_WINDOWPOSCHANGING と、活性にする段の後に描く。
    steps.splice(2..2, [
        send(WM_NCPAINT, Param::Value(1), Param::Value(0), Check::Nothing),
        send(WM_ERASEBKGND, Param::Dc, Param::Value(0), Check::Erase(hwnd)),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: SWP_ZORDER_CHANGED }, Check::Nothing),
    ]);
    steps.push(Step::Effect(Effect::Arranged));
    steps
}

/// 前面でない活性のウィンドウ `hwnd` を前面にする段 (Windows 実機 guest/sdlwindow.golden:
/// WM_NCACTIVATE (1)、Z 順の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED)。もう一番前にある
/// WS_EX_TOPMOST のウィンドウの Z 順は変わらないので、描き直しと WM_WINDOWPOSCHANGED は無い (guest/dxclick.golden)。
///
/// # 契約
/// - 後: 前面にする効果と、Windows と同じ順に送る段 @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
pub(crate) fn foreground_steps(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    let mut steps = vec![
        Step::Effect(Effect::Foreground),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_ZORDER })),
    ];
    if user.window(hwnd.0).is_none_or(|window| window.ex_style & crate::place::WS_EX_TOPMOST == 0) {
        steps.extend([
            send(WM_NCPAINT, Param::Value(1), Param::Value(0)),
            Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: SWP_ZORDER_CHANGED }),
            Step::Effect(Effect::Arranged),
        ]);
    }
    steps
}

/// # 契約
/// - 拒む: ホストのウィンドウがフォーカスを持たないか、別のスレッドのウィンドウが前面へ来る途中なら `End`
/// - 後: 活性のウィンドウ。それが無いか前面でなければ他のアプリのウィンドウ @test(sake::guests otherwin::the_default_host_matches_windows)
pub(crate) fn get_foreground_window(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let activation = &ctx.dll().desktop.activation;
    // 別のスレッドのウィンドウを前面にしてから、そのスレッドが活性にするまでの答えは測っていない。
    if activation.coming().is_some() {
        return Err(unsupported("GetForegroundWindow", User32Case::ForegroundComing));
    }
    if !activation.focused() {
        return Err(unsupported("GetForegroundWindow", User32Case::OtherAppWindowForeground));
    }
    // まだ活性のウィンドウが無いか前面でない: 前面は他のアプリのウィンドウ (Windows 実機 guest/sdlwindow.golden)。
    Ok(Reply::Return(activation.foreground().map(|hwnd| hwnd.0).absent(Absent::Unset, OTHER_APP_WINDOW)))
}
