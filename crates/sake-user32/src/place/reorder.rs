//! 隠れた最上位のウィンドウだけがあり他のアプリが前面のときの、重なりの順を替える SetWindowPos (位置と大きさを替えない形) と
//! BringWindowToTop。決まりは [`sake_user32_core::restack`] (Windows 実機 guest/zorder.golden)。
//!
//! 送る順: 組の前から WM_WINDOWPOSCHANGING。活性にするなら、前の活性のウィンドウを非活性にし、組の前から活性にする
//! ウィンドウまでへもう一度 WM_WINDOWPOSCHANGING を送ってから活性にする (前に活性のウィンドウが無ければ、スレッドの最上位のウィンドウの全てへ
//! WM_ACTIVATEAPP)。最後に、順の変わったウィンドウへ WM_WINDOWPOSCHANGED。

use crate::seq::Words;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_user32_core::restack::{After, Place, Plan};

use crate::cases::User32Case;
use crate::input::api::OTHER_APP_WINDOW;
use crate::input::{OTHER_APP_THREAD, handed_over, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};

/// SWP_NOSIZE | SWP_NOMOVE。
pub(crate) const RAISE: u32 = 0x0003;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
pub(crate) const ORDER: u32 = 0x0013;
/// 順の変わったウィンドウの WM_WINDOWPOSCHANGED の旗 (ORDER に SWP_NOREDRAW・SWP_NOCLIENTSIZE・SWP_NOCLIENTMOVE)。
const MOVED: u32 = 0x181B;
/// HWND_TOP と HWND_BOTTOM。
const HWND_TOP: u32 = 0;
const HWND_BOTTOM: u32 = 1;
/// HWND_TOPMOST と HWND_NOTOPMOST。
const HWND_TOPMOST: u32 = u32::MAX;
const HWND_NOTOPMOST: u32 = u32::MAX - 1;

/// 最上位のウィンドウの全てが、隠れていて常に手前でもないか。
fn all_hidden(user: &User) -> bool {
    let mut all = true;
    for window in user.windows.values() {
        if crate::family::listed(window.family) {
            all = all && !window.visible() && window.ex_style & crate::frame::WS_EX_TOPMOST == 0;
        }
    }
    all
}

/// この形で扱える呼び出しか。
///
/// # 契約
/// - 後: 旗が [`RAISE`] か [`ORDER`]、後ろの窓が HWND_TOPMOST・HWND_NOTOPMOST でなく、`hwnd` が最上位で、見える最上位のウィンドウも
///   常に手前のウィンドウも前面のウィンドウも無ければ真 @test(sake::guests zorder::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux はウィンドウの表の繰り返しの閉包で内部の誤りになるので、本体は信じる。形は guest/zorder.golden の試験で守る。
pub(crate) fn applies(user: &User, hwnd: Hwnd, after: u32, flags: u32) -> bool {
    let activation = &user.desktop.activation;
    matches!(flags, RAISE | ORDER)
        && !matches!(after, HWND_TOPMOST | HWND_NOTOPMOST)
        && user.window(hwnd.0).is_some_and(|window| crate::family::listed(window.family))
        && activation.foreground().is_none()
        && activation.coming().is_none()
        && all_hidden(user)
}

/// 後ろの窓の語。
const fn word(after: After<Hwnd>) -> u32 {
    match after {
        After::Window(window) => window.0,
        After::Bottom => HWND_BOTTOM,
        After::Foreign => OTHER_APP_WINDOW,
    }
}

/// 重なりの順を替える ([`applies`] の呼び出し)。
///
/// # 契約
/// - 前: [`applies`] @caller
/// - 拒む: [`sake_user32_core::restack::Unmeasured`] の組み合わせ、活性でないウィンドウを活性にしながら下へ沈める、別のスレッドの
///   ウィンドウが活性のまま活性にするなら `End`
/// - 後: 自身の後ろなら何もせず TRUE。無いウィンドウの後ろなら ERROR_INVALID_WINDOW_HANDLE で FALSE。他は上の順の列を始めて TRUE。
///   活性にするか、IME のウィンドウの持ち主を先頭か末尾へ動かすなら最後のエラーは 0 @test(sake::guests zorder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux は知らせるウィンドウの繰り返しの閉包で内部の誤りになるので、本体は信じる。
pub(crate) fn reorder(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, after: u32, flags: u32) -> Result<Reply, End> {
    const TRUE: u32 = 1;
    const FALSE: u32 = 0;
    let thread = ctx.at().thread;
    if after == hwnd.0 {
        return Ok(Reply::Return(TRUE));
    }
    let place = match after {
        HWND_TOP => Place::Top,
        HWND_BOTTOM => Place::Bottom,
        other if ctx.dll().window(other).is_none() => return ctx.fail(WinError::INVALID_WINDOW_HANDLE, FALSE),
        other => Place::Under(Hwnd(other)),
    };
    let activate = flags == RAISE;
    let active = ctx.dll().desktop.activation.active();
    let switching = activate && active != Some(hwnd);
    if switching && (place == Place::Bottom || active.is_some_and(|active| ctx.dll().window(active.0).is_none_or(|window| window.thread != thread))) {
        return Err(unsupported(api, User32Case::OtherZOrder));
    }
    let plan: Plan<Hwnd> = ctx.dll().restack_plan(hwnd, place).map_err(|_unmeasured| unsupported(api, User32Case::OtherZOrder))?;
    let mut changing = Vec::new();
    for (window, after) in &plan.changing {
        let flags = if *window == hwnd { flags } else { ORDER };
        let pos = WindowPos { hwnd: *window, after: word(*after), rect: [0; 4], flags };
        changing.push(Step::Send(Send { hwnd: *window, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(pos), check: Check::Nothing }));
    }
    let mut steps = changing.clone();
    steps.push(Step::Effect(Effect::Restack { hwnd, after }));
    if switching {
        if let Some(previous) = active {
            steps.extend(handed_over(previous));
        }
        // 活性にする段の 2 回目の WM_WINDOWPOSCHANGING は、組の前から活性にするウィンドウまで (Windows 実機)。
        let mut reached = false;
        for (step, (window, _)) in changing.into_iter().zip(&plan.changing) {
            if !reached {
                steps.push(step);
                reached = *window == hwnd;
            }
        }
        if !reached {
            return Err(sake::win::state("動かすウィンドウへ知らせていない"));
        }
        steps.push(Step::Effect(Effect::ActivateInPlace(hwnd)));
        if active.is_none() {
            for window in &plan.order {
                if ctx.dll().window(window.0).is_some_and(|window| window.thread == thread) {
                    steps.push(Step::Send(Send::values(*window, Words { message: WM_ACTIVATEAPP, wparam: 1, lparam: OTHER_APP_THREAD })));
                }
            }
        }
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_NCACTIVATE, wparam: 0, lparam: 0 })));
        steps.push(Step::Send(Send::values(hwnd, Words { message: WM_ACTIVATE, wparam: 1, lparam: 0 })));
        steps.push(Step::FocusIfNone(hwnd));
    }
    for (window, after) in &plan.changed {
        let lparam = Param::Placed { hwnd: *window, after: word(*after), flags: MOVED };
        steps.push(Step::Send(Send { hwnd: *window, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam, check: Check::Nothing }));
    }
    let owner_moved = ctx.dll().ime_owner(thread) == Some(hwnd) && matches!(place, Place::Top | Place::Bottom);
    if activate || owner_moved {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}
