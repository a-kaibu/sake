//! 前面のウィンドウの関数: SetForegroundWindow と GetForegroundWindow。

use super::api::{OTHER_APP_WINDOW, take_activation};
use super::{Focused, Place, Raise as Moved, activated_steps, SWP_ZORDER, SWP_ZORDER_CHANGED, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activation_steps, deliver, deactivation_steps, OTHER_APP_THREAD};
use sake::end::End;
use sake::win::{Reply, state};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use core::fmt::Debug;
use kome::ThreadId;
use sake_save::Save;
use sake_user32_core::setforeground::{Activity, Bring, Fronting, HostFocus, PlainWindows, Raise, Rank};
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};

/// SetForegroundWindow の借りる状態。
pub(crate) fn fronting<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Fronting<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    let activation = &user.desktop.activation;
    let activity = Activity {
        focus: if activation.focused() { HostFocus::Held } else { HostFocus::Lost },
        rank: if activation.behind() { Rank::Behind } else { Rank::Front },
        active: activation.active(),
    };
    Fronting { windows: &user.windows, plain: user, thread, activity }
}

impl PlainWindows for User {
    fn plainly_captioned(&self, hwnd: Hwnd) -> bool {
        self.window(hwnd.0).is_some_and(|window| crate::place::fit::plainly_captioned(window, self.bars.has(hwnd)))
    }
}

impl Carry<User> for Raise {
    /// # 契約
    /// - 拒む: 別のスレッドのウィンドウの [`crate::across::set_foreground`] の拒むものなら `End`
    /// - 後: 形の列を始めて TRUE。活性のウィンドウが無ければ [`claim_steps`] の列で最後のエラーは 0 @test(sake::guests unitywin::the_default_host_matches_windows)。他は前の活性を外し、活性化の列を始めて TRUE を返す
    /// - 順序: 前の活性を外してから活性化の列を送る
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, _: Keep<N>) -> Result<Carried<(), N>, End> {
        let thread = ctx.at().thread;
        let reply = match self {
            Raise::Desktop { active } => to_desktop(ctx, active)?,
            Raise::Across { owner, hwnd } => crate::across::set_foreground(ctx, owner, hwnd)?,
            Raise::Bring { hwnd, how } => bring(ctx, thread, hwnd, how)?,
        };
        Ok(Carried::Later(reply))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("SetForegroundWindow は頼みから戻らない"))
    }
}

/// 呼んだスレッドのウィンドウ `hwnd` を `how` の形で前面にする。
fn bring(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, how: Bring) -> Result<Reply, End> {
    const API: &str = "SetForegroundWindow";
    match how {
        Bring::Foreground => seq::run(ctx, thread, foreground_steps(ctx.dll(), hwnd), Done::Value(TRUE)),
        Bring::Already => Err(state("もう前面のウィンドウは頼まれない")),
        Bring::Claim => {
            take_activation(ctx, API, hwnd)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            // 次にメッセージを取り出すときに、最後のエラーが 0 になる (Windows 実機 guest/unitywin.golden の pump・unityswap.golden)。
            let (user, _, env) = ctx.parts();
            deliver(user, env, hwnd, vec![Step::Succeed])?;
            seq::run(ctx, thread, claim_steps(hwnd), Done::Value(TRUE))
        }
        Bring::Activate => {
            let previous = take_activation(ctx, API, hwnd)?;
            let steps = activation_steps(ctx.dll(), hwnd, previous, Moved::Moved)?;
            seq::run(ctx, thread, steps, Done::Value(TRUE))
        }
    }
}

/// デスクトップを前面にする。前面の活性のウィンドウ `active` は非活性になる (Windows 実機 guest/flashmore.golden の background)。
///
/// # 契約
/// - 後: 活性を外して非活性化の知らせを送り TRUE @test(sake::guests flashmore::the_default_host_matches_windows)
fn to_desktop(ctx: &mut Ctx<'_, '_, User>, active: Hwnd) -> Result<Reply, End> {
    let thread = ctx.at().thread;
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
