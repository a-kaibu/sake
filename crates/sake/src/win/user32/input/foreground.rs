//! 前面のウィンドウの関数: SetForegroundWindow と GetForegroundWindow。

#[cfg(kani)]
mod proofs;

use super::api::{OTHER_APP_WINDOW, own_window, take_activation};
use super::{Raise, SWP_ZORDER, SWP_ZORDER_CHANGED, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING, activation_steps};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::defproc::{WM_ERASEBKGND, WM_NCPAINT};
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::win::user32::{Hwnd, User};

/// 呼んだスレッドのウィンドウを前面にする形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bring {
    /// もう活性で前面: 何も送らない。
    Already,
    /// 活性だが前面でない: 前面にする列だけ。
    Foreground,
    /// 別のウィンドウが活性: 活性化の列。
    Activate,
}

/// 見えるか `visible`、ホストのフォーカス `focused`、活性のウィンドウ `active` とそれが前面でないか `behind` から、`hwnd` を前面にする形。
///
/// # 契約
/// - 拒む: 前面でない隠れたウィンドウ、他のアプリが前面、活性のウィンドウが無い、の順に見た最初の違い @kani(user_foreground_bring)
/// - 後: `hwnd` が活性なら前面かどうかで [`Bring::Already`] か [`Bring::Foreground`]、他が活性なら [`Bring::Activate`] @test(the_sdlwindow_scenario_translated_matches_windows) @kani(user_foreground_bring)
///
/// 篩型で絞らない: 状態の組はどれでも (場合を分けるだけ)
#[flux_rs::spec(fn(bool, bool, bool, Option<Hwnd>, Hwnd) -> Result<Bring, User32Case>)]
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
        None => Err(User32Case::NoActiveWindow),
        Some(active) if active.0 != hwnd.0 => Ok(Bring::Activate),
        Some(_) if behind => Ok(Bring::Foreground),
        Some(_) => Ok(Bring::Already),
    }
}

/// # 契約
/// - 拒む: 別のスレッドのウィンドウの [`crate::win::user32::across::set_foreground`] の拒むもの、前面でない隠れたウィンドウ、他のアプリが前面のとき、活性のウィンドウが無いときなら `End`
/// - 後: もう前面なら (隠れていても) TRUE @test(sake::guests dlgstart::the_default_host_matches_windows)。他は前の活性を外し、活性化の列を始めて TRUE を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の活性を外した後で列を作る途中で止まる
/// - 順序: 前の活性を外してから活性化の列を送る
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_foreground_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetForegroundWindow";
    let owner = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?.thread;
    if owner != at.thread {
        return crate::win::user32::across::set_foreground(ctx, owner, Hwnd(hwnd));
    }
    let window = own_window(ctx, API, hwnd)?;
    let handle = Hwnd(hwnd);
    let activation = &ctx.dll().desktop.activation;
    match bring_case(window.visible, activation.focused(), activation.behind(), activation.active(), handle).map_err(|case| unsupported(API, case))? {
        Bring::Foreground => return seq::run(ctx, at.thread, foreground_steps(ctx.dll(), handle), Done::Value(TRUE)),
        Bring::Already => return Ok(Reply::Return(TRUE)),
        Bring::Activate => {}
    }
    let previous = take_activation(ctx, API, handle)?;
    let steps = activation_steps(ctx.dll(), handle, previous, Raise::Moved)?;
    seq::run(ctx, at.thread, steps, Done::Value(TRUE))
}

/// 前面でない活性のウィンドウ `hwnd` を前面にする段 (Windows 実機 guest/sdlwindow.golden:
/// WM_NCACTIVATE (1)、Z 順の WM_WINDOWPOSCHANGING、WM_NCPAINT、WM_ERASEBKGND、WM_WINDOWPOSCHANGED)。もう一番前にある
/// WS_EX_TOPMOST のウィンドウの Z 順は変わらないので、描き直しと WM_WINDOWPOSCHANGED は無い (guest/dxclick.golden)。
///
/// # 契約
/// - 後: 前面にする効果と、Windows と同じ順に送る段 @test(the_sdlwindow_scenario_translated_matches_windows) @test(sake::guests dxclick::the_default_host_matches_windows)
pub(in crate::win::user32) fn foreground_steps(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let send = |message, wparam, lparam| Step::Send(Send { hwnd, message, wparam, lparam, check: Check::Nothing });
    let mut steps = vec![
        Step::Effect(Effect::Foreground),
        send(WM_NCACTIVATE, Param::Value(1), Param::Value(0)),
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_ZORDER })),
    ];
    if user.window(hwnd.0).is_none_or(|window| window.ex_style & crate::win::user32::place::WS_EX_TOPMOST == 0) {
        steps.extend([
            send(WM_NCPAINT, Param::Value(1), Param::Value(0)),
            Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(hwnd) }),
            send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: SWP_ZORDER_CHANGED, since: None }),
            Step::Effect(Effect::Arranged),
        ]);
    }
    steps
}

/// # 契約
/// - 拒む: ホストのウィンドウがフォーカスを持たないか、別のスレッドのウィンドウが前面へ来る途中なら `End`
/// - 後: 活性のウィンドウ。それが無いか前面でなければ他のアプリのウィンドウ @test(sake::guests otherwin::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn get_foreground_window(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let activation = &ctx.dll().desktop.activation;
    // 別のスレッドのウィンドウを前面にしてから、そのスレッドが活性にするまでの答えは測っていない。
    if activation.coming().is_some() {
        return Err(unsupported("GetForegroundWindow", User32Case::ForegroundComing));
    }
    if !activation.focused() {
        return Err(unsupported("GetForegroundWindow", User32Case::OtherAppWindowForeground));
    }
    // まだ活性のウィンドウが無いか前面でない: 前面は他のアプリのウィンドウ (Windows 実機 guest/sdlwindow.golden)。
    Ok(Reply::Return(activation.foreground().map_or(OTHER_APP_WINDOW, |hwnd| hwnd.0)))
}
