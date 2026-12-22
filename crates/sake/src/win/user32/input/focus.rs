//! フォーカスと活性のウィンドウの API (SetFocus・GetFocus・GetActiveWindow)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::input::api::{OTHER_APP_WINDOW, own_window, take_activation};
use crate::win::user32::input::{self, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGING};
use crate::win::user32::seq::{self, Done, Effect, Param, Send, Step, Check, WindowPos};
use crate::win::user32::{Hwnd, User};

/// SetFocus がフォーカスを移す道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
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
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<Hwnd>, Option<Hwnd>, Hwnd, Hwnd) -> Way)]
fn way(current: Option<Hwnd>, active: Option<Hwnd>, target: Hwnd, top: Hwnd) -> Way {
    if current == Some(target) {
        Way::Kept
    } else if active == Some(top) {
        Way::Within
    } else {
        Way::Activate
    }
}

/// # 契約
/// - 拒む: NULL、呼んだスレッドのウィンドウでない、WS_DISABLED のウィンドウかその子孫、[`activate_hidden`] の拒むものなら `End`
/// - 後: もうフォーカスがあればそのハンドル。親を辿った先のウィンドウが活性ならフォーカスを移して前のフォーカスを返す列を、活性でなければ先に活性にする列を始める @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼んだスレッドの待ち行列を作った後で拒む
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_focus(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "SetFocus";
    if hwnd == 0 {
        return Err(unsupported(API, User32Case::NullFocus));
    }
    own_window(ctx, API, hwnd)?;
    let handle = Hwnd(hwnd);
    crate::win::user32::msg::ensure_queue_in(ctx, at.thread)?;
    let current = crate::win::user32::msg::queue(ctx.dll_mut(), at.thread)?.focus.hwnd();
    let line = crate::win::user32::family::lineage(ctx.dll(), handle);
    let top = line.last().copied().unwrap_or(handle);
    let way = way(current, ctx.dll().desktop.activation.active(), handle, top);
    if way != Way::Kept && line.iter().any(|entry| ctx.dll().window(entry.0).is_some_and(|window| window.style & crate::win::user32::family::WS_DISABLED != 0)) {
        return Err(unsupported(API, User32Case::FocusDisabled));
    }
    match way {
        Way::Kept => Ok(Reply::Return(hwnd)),
        Way::Within => seq::refocus(ctx, at.thread, handle),
        Way::Activate => activate_hidden(ctx, top, handle),
    }
}

/// 隠れた活性でないウィンドウ `top` を活性にしてから、その中の `focus` へフォーカスを移す (SetFocus)。
///
/// Windows 実機の順: 最後のエラーを 0 にし、WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOMOVE、後ろは前面のアプリのウィンドウ)・
/// WM_ACTIVATEAPP・WM_NCACTIVATE (日本語の Windows か、最後の入力を受けたプロセスでは前面になって 1、他では他のアプリが前面のままで 0)・WM_ACTIVATE の後で `focus` へ移す。DefWindowProcA は WM_ACTIVATE で `top` へフォーカスを当てる
/// (`top` から `focus` へ移る) が、DefDlgProcA は当てない (フォーカスの無いところから移る。guest/dlgheld.golden)。`top` は
/// 作ったときから並びの先頭にいるので、WM_WINDOWPOSCHANGED は届かない。
///
/// # 契約
/// - 拒む: `top` か他のウィンドウが見えるか、他のアプリが前面か、[`take_activation`] の拒むものなら `End`
/// - 後: 上の列を始め、`focus` へ移す前のフォーカスを返す @test(sake::guests hidfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の活性を外した後で列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Hwnd) -> Result<Reply, End>)]
fn activate_hidden(ctx: &mut Ctx<'_, '_, User>, top: Hwnd, focus: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetFocus";
    if ctx.dll().windows.values().any(|window| crate::win::user32::family::listed(window.family) && window.visible) {
        return Err(unsupported(API, User32Case::InactiveAmongShown));
    }
    if !ctx.dll().desktop.activation.focused() {
        return Err(unsupported(API, User32Case::ShowForegroundElsewhere));
    }
    let previous = take_activation(ctx, API, top)?;
    // 前面へ来るかは、測った二つの Windows で違う (guest/hidfocus.ja-golden・hidfocus.golden)。
    // 最後の入力を受けたプロセスは、どちらでも前面へ来る (guest/dlgstart.golden)。
    let sent = ctx.dll().desktop.sender == Some(ctx.core().process);
    let (activate, front) = match ctx.core().code_page {
        CodePage::Western if !sent => (Effect::ActivateBehind(top), 0),
        CodePage::Japanese | CodePage::Western => (Effect::Activate(top), 1),
    };
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: top, message, wparam, lparam, check: Check::Nothing });
    let steps = vec![
        Step::Succeed,
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: top, after: OTHER_APP_WINDOW, rect: [0; 4], flags: input::SWP_ZORDER })),
        Step::Effect(activate),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous)),
        send(WM_NCACTIVATE, Param::Value(front), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
    ];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Refocus(focus))
}

/// # 契約
/// - 拒む: なし
/// - 後: 呼んだスレッドのフォーカスのウィンドウ。無ければ 0
/// - 変える: なし
pub(in crate::win::user32) fn get_focus(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let at = ctx.at();
    let focus = ctx.dll().queues.get(&at.thread).and_then(|queue| queue.focus.hwnd());
    Ok(Reply::Return(focus.map_or(0, |hwnd| hwnd.0)))
}

/// GetActiveWindow の答え: 活性のウィンドウ `active` を呼んだスレッドが作ったか (`own`)。
///
/// # 契約
/// - 後: 呼んだスレッドの活性のウィンドウのハンドル、他は NULL @test(sake::guests dxmenu::the_default_host_matches_windows) @kani(user_active_word)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Option<Hwnd>, bool) -> u32)]
pub(in crate::win::user32) const fn active_word(active: Option<Hwnd>, own: bool) -> u32 {
    match active {
        Some(hwnd) if own => hwnd.0,
        Some(_) | None => 0,
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 活性のウィンドウを呼んだスレッドが作っていればそのハンドル、他は NULL。最後のエラーは変えない @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn get_active_window(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    let thread = ctx.at().thread;
    let active = ctx.dll().desktop.activation.active();
    let own = active.is_some_and(|hwnd| ctx.dll().window(hwnd.0).is_some_and(|window| window.thread == thread));
    Ok(Reply::Return(active_word(active, own)))
}
