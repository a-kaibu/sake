//! 見える最上位のウィンドウの重なりの順と活性を替える列。決まりは [`sake_user32_core::fronting`]
//! (Windows 実機 guest/activate.golden)。
//!
//! 送る順は呼び出しで違う。SetActiveWindow と SetFocus は、前の活性を外し、WM_WINDOWPOSCHANGING・描き直し・
//! WM_WINDOWPOSCHANGED の後で活性にする。SetWindowPos と BringWindowToTop は、WM_WINDOWPOSCHANGING の後で前の活性を外し、
//! もう一度 WM_WINDOWPOSCHANGING を送って活性にしてから、描き直して WM_WINDOWPOSCHANGED を送る。

use crate::seq::Words;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::fronting::{self, Desk, Plan, To};
use sake_user32_core::restack::Unmeasured;
use sake_user32_core::showing::Told;
use sake_user32_core::styles::WS_MAXIMIZE;

use super::api::{WM_ERASEBKGND, WM_NCPAINT};
use super::quiet::taken;
use super::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::cases::User32Case;
use crate::group::yield_steps;
use crate::seq::{self, Check, Done, Effect, ISC_SHOWUIALL, Param, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS, WindowPos};
use crate::{Hwnd, User};

/// SWP_NOREDRAW。
const SWP_NOREDRAW: u32 = 0x0008;

/// 常に手前の見えるウィンドウがあるか。
pub(crate) fn topmost_shown(user: &User) -> bool {
    let mut found = false;
    for window in user.windows.values() {
        found = found || (window.visible() && window.ex_style & crate::frame::WS_EX_TOPMOST != 0);
    }
    found
}

/// 最小化していない、見える最上位のウィンドウか。
const fn restored(window: &crate::Window) -> bool {
    crate::family::listed(window.family) && window.visible() && window.style & 0x2000_0000 == 0
}

/// 最小化も最大化もしていない、見える最上位のウィンドウか。
const fn shown_top(window: &crate::Window) -> bool {
    restored(window) && window.style & WS_MAXIMIZE == 0
}

/// メニューと子が無く、最小化も最大化もしていない、見える最上位のウィンドウか。
const fn plain(window: &crate::Window, menu: bool) -> bool {
    shown_top(window) && !menu && window.children.is_empty()
}

/// `root` と、その持たれるウィンドウの全てが [`plain`] か。
fn plain_group(user: &User, root: Hwnd) -> bool {
    let mut all = true;
    for handle in user.desktop.stack.front_first() {
        if let Some(window) = user.windows.get(handle)
            && (*handle == root || crate::family::owner(window.family) == Some(root))
        {
            all = all && plain(window, user.bars.has(*handle));
        }
    }
    all
}

/// 呼び出しの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    /// SetWindowPos の SWP_NOACTIVATE つき。`given` は渡した位置と大きさ。
    Order { to: To<Hwnd>, given: [i32; 4] },
    /// SetWindowPos の SWP_NOACTIVATE なしと BringWindowToTop。`given` は渡した位置と大きさ。
    Bring { given: [i32; 4] },
    /// SetActiveWindow。
    Activate,
    /// 壊す活性の持たれるウィンドウから持ち主へ戻す ([`returning`])。
    Return,
    /// SetFocus。活性にしてフォーカスを当てた後で、もう一度そのウィンドウ自身からフォーカスを移す。
    Focus,
}

/// この形で扱える呼び出しか。
///
/// # 契約
/// - 後: アプリが前面で、常に手前の見えるウィンドウが無く、活性のウィンドウと `hwnd` が同じスレッドで、`hwnd` の持ち主の組の全てが
///   メニューと子の無い最小化も最大化もしていない見える最上位のウィンドウなら真 @test(sake::guests activate::the_default_host_matches_windows)
// Flux はウィンドウの表の繰り返しの閉包で内部の誤りになるので、本体は信じる。形は guest/activate.golden の試験で守る。
pub(crate) fn applies(user: &User, hwnd: Hwnd) -> bool {
    let activation = &user.desktop.activation;
    let Some(window) = user.window(hwnd.0) else { return false };
    let same_thread = match activation.active() {
        Some(active) => user.window(active.0).is_some_and(|active| active.thread == window.thread),
        None => false,
    };
    // 持ち主の無いウィンドウは、自分が組の元。
    let root = crate::family::owner(window.family).absent(Absent::NotFound, hwnd);
    activation.focused() && !activation.behind() && same_thread && plain(window, user.bars.has(hwnd)) && plain_group(user, root) && !topmost_shown(user)
}

/// `one` の WM_WINDOWPOSCHANGING の段。
pub(crate) const fn placing(message: u32, one: &Told<Hwnd>) -> Step {
    placing_at(message, one, [0; 4])
}

/// [`placing`] の、位置と大きさが `rect` のもの。
const fn placing_at(message: u32, one: &Told<Hwnd>, rect: [i32; 4]) -> Step {
    let pos = WindowPos { hwnd: one.window, after: one.behind.word(), rect, flags: one.flags };
    Step::Send(Send { hwnd: one.window, message, wparam: Param::Value(0), lparam: Param::Pos(pos), check: Check::Nothing })
}

/// `one` の、置き場所を今のウィンドウから作る WM_WINDOWPOSCHANGED の段。
pub(crate) const fn placed(one: &Told<Hwnd>) -> Step {
    let lparam = Param::Placed { hwnd: one.window, after: one.behind.word(), flags: one.flags };
    Step::Send(Send { hwnd: one.window, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam, check: Check::Nothing })
}

/// [`applies`] の呼び出しの列を始める。`then` は終わったあとの続き。
///
/// # 契約
/// - 前: [`applies`] @caller
/// - 拒む: [`Unmeasured`] の組み合わせと、活性のウィンドウを動かして順の変わる SWP_NOACTIVATE なしの呼び出しなら `End`
/// - 後: [`fronting::plan`] の通りの列を始め、終われば `then` @test(sake::guests activate::the_default_host_matches_windows)
// Flux は知らせるウィンドウの繰り返しの閉包で内部の誤りになるので、本体は信じる。
pub(crate) fn start(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, call: Call, then: Done) -> Result<Reply, End> {
    let thread = ctx.thread();
    let steps = steps(ctx.dll(), api, hwnd, call)?;
    seq::run(ctx, thread, steps, then)
}

/// 壊す活性のウィンドウ `gone` から `next` へ活性を移す段。[`SetActiveWindow`](Call::Activate) と同じ列 (guest/twotop.golden)。
/// 扱う形でなければ `None`。
///
/// # 契約
/// - 後: 前面のアプリで、常に手前の見えるウィンドウが無く、`next` がメニューと子の無い見える最上位のウィンドウで、その持ち主の組の
///   全てにメニューと子が無ければ、活性を移す段 @test(sake::guests twotop::the_default_host_matches_windows)
pub(crate) fn handover(user: &User, api: &'static str, gone: Hwnd, next: Hwnd) -> Result<Option<Vec<Step>>, End> {
    let activation = &user.desktop.activation;
    let Some(window) = user.window(next.0) else { return Ok(None) };
    let root = crate::family::owner(window.family).absent(Absent::NotFound, next);
    let usable = activation.focused() && !activation.behind() && activation.active() == Some(gone) && !topmost_shown(user);
    if !usable || !plain(window, user.bars.has(next)) || !bare_group(user, root) {
        return Ok(None);
    }
    steps(user, api, next, Call::Activate).map(Some)
}

/// 壊す活性のウィンドウ `gone` から、その見える持ち主 `owner` へ活性を戻す段 (guest/childowner.golden。持ち主の子とメニューは列を変えない)。
/// 扱う形でなければ `None`。
///
/// # 契約
/// - 後: 前面のアプリで、常に手前の見えるウィンドウが無く、`owner` が最小化していない見える最上位のウィンドウ (最大化していてもよい) なら、活性を移す段
///   @test(sake::guests childowner::the_default_host_matches_windows)
pub(crate) fn returning(user: &User, api: &'static str, gone: Hwnd, owner: Hwnd) -> Result<Option<Vec<Step>>, End> {
    let activation = &user.desktop.activation;
    let usable = activation.focused() && !activation.behind() && activation.active() == Some(gone) && !topmost_shown(user);
    if !usable || !user.window(owner.0).is_some_and(restored) {
        return Ok(None);
    }
    steps(user, api, owner, Call::Return).map(Some)
}

/// `root` と、その持たれるウィンドウの全てに、メニューと子が無いか。
fn bare_group(user: &User, root: Hwnd) -> bool {
    let mut all = true;
    for handle in user.desktop.stack.front_first() {
        if let Some(window) = user.windows.get(handle)
            && (*handle == root || crate::family::owner(window.family) == Some(root))
        {
            all = all && !user.bars.has(*handle) && window.children.is_empty();
        }
    }
    all
}

/// 組 `group` のウィンドウ `hwnd` に、組の外の見えるウィンドウが重なっているか。
// Flux はウィンドウの表の繰り返しで内部の誤りになるので、本体は信じる。形は guest/twotop.golden と guest/activate.golden の試験で守る。
pub(crate) fn covered(user: &User, group: &[Hwnd], hwnd: Hwnd) -> bool {
    let Some(rect) = user.window(hwnd.0).map(|window| window.window) else { return false };
    let mut met = false;
    for other in user.desktop.stack.front_first() {
        let overlaps = user.window(other.0).is_some_and(|other| other.visible() && !other.window.intersect(rect).is_empty());
        met = met || (overlaps && *other != hwnd && !group.contains(other));
    }
    met
}

/// `hwnd` への呼び出し `call` の段。
///
/// # 契約
/// - 拒む: 活性のウィンドウが無ければ内部の不変条件の違反。並びの形が測ったもの以外なら `OtherZOrder`
/// - 後: 呼び出しの段 @test(sake::guests activate::the_default_host_matches_windows)
fn steps(user: &User, api: &'static str, hwnd: Hwnd, call: Call) -> Result<Vec<Step>, End> {
    let active = user.desktop.activation.active().ok_or(state("活性のウィンドウが無い"))?;
    let to = match call {
        Call::Order { to, .. } => to,
        Call::Bring { .. } | Call::Activate | Call::Return | Call::Focus => To::Active,
    };
    let owner = |window: Hwnd| user.windows.get(&window).and_then(|window| crate::family::owner(window.family));
    let desk = Desk { order: user.desktop.stack.front_first(), ime_host: user.desktop.ime_host };
    let found = if call == Call::Return { fronting::handed_back(desk, hwnd, owner) } else { fronting::plan(desk, hwnd, to, owner) };
    let plan: Plan<Hwnd> = found.map_err(|_unmeasured: Unmeasured| unsupported(api, User32Case::OtherZOrder))?;
    let switching = to == To::Active && active != hwnd;
    if to == To::Active && !switching && plan.moved {
        return Err(unsupported(api, User32Case::OtherZOrder));
    }
    // 呼び出しのウィンドウの WM_WINDOWPOSCHANGING は、SWP_NOMOVE・SWP_NOSIZE でも渡した位置と大きさを持つ (guest/qlieform.golden)。
    let given = match call {
        Call::Order { given, .. } | Call::Bring { given } => given,
        Call::Activate | Call::Return | Call::Focus => [0; 4],
    };
    let mut changing = Vec::new();
    for one in &plan.changing {
        let rect = if one.window == hwnd { given } else { [0; 4] };
        changing.push(placing_at(WM_WINDOWPOSCHANGING, one, rect));
    }
    let mut arranged = Vec::new();
    if plan.moved {
        arranged.push(Step::Effect(match to {
            To::Top | To::Active => Effect::Raise(hwnd),
            To::Bottom => Effect::Restack { hwnd, after: 1 },
            To::Under(above) => Effect::Restack { hwnd, after: above.0 },
        }));
    }
    let mut drawn = Vec::new();
    let mut changed = Vec::new();
    for one in &plan.changed {
        let window = user.window(one.window.0).ok_or(state("描き直すウィンドウが無い"))?;
        // 隠れたウィンドウは描き直さないことも知らせる (guest/twotop.golden の destroy.active の a)。
        // 持ち主へ戻すときの壊す活性のウィンドウは、段を作る時には見えていても、段の中で先に隠す。
        let leaving = call == Call::Return && one.window == active;
        let hidden = if window.visible() && !leaving { 0 } else { SWP_NOREDRAW };
        changed.push(placed(&Told { flags: one.flags | hidden, ..*one }));
        // 他の組のウィンドウと重なっていなければ描き直さない (guest/twotop.golden の activate.a、guest/activate.golden の bottom)。
        if !covered(user, &plan.group, one.window) {
            continue;
        }
        let rect = window.window;
        drawn.push(Step::Effect(Effect::Uncover { hwnd: one.window, rect }));
        drawn.push(Step::Send(Send { hwnd: one.window, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::Nothing }));
        drawn.push(Step::Send(Send { hwnd: one.window, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(one.window) }));
    }
    // 活性にする呼び出しと、活性のウィンドウを動かす呼び出しは、最後のエラーを 0 にする。
    let mut steps = if to == To::Active || active == hwnd { vec![Step::Succeed] } else { Vec::new() };
    match (call, switching) {
        (Call::Activate | Call::Return | Call::Focus, true) => {
            steps.extend(yield_steps(active, hwnd));
            steps.extend(changing);
            steps.extend(arranged);
            steps.extend(drawn);
            steps.extend(changed);
            // 最大化した、メニューの行のある持ち主へ戻すと、知らせの後にメニューの行を初期化し直す (guest/maxowner.golden)。
            if call == Call::Return && user.bars.has(hwnd) && user.window(hwnd.0).is_some_and(|window| window.style & WS_MAXIMIZE != 0) {
                steps.push(crate::menu::init::init_step(hwnd));
            }
            steps.extend(taken(active, hwnd));
            if call == Call::Focus {
                // 同じウィンドウの中の移し直しは、IME の状態の窓の開閉を知らせない。
                steps.extend([
                    Step::Effect(Effect::StatusClose(hwnd)),
                    Step::Send(Send::values(hwnd, Words { message: WM_KILLFOCUS, wparam: hwnd.0, lparam: 0 })),
                    Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 0, lparam: ISC_SHOWUIALL })),
                    Step::Send(Send::values(hwnd, Words { message: WM_IME_SETCONTEXT, wparam: 1, lparam: ISC_SHOWUIALL })),
                    Step::Effect(Effect::StatusOpen(hwnd)),
                    Step::Send(Send::values(hwnd, Words { message: WM_SETFOCUS, wparam: hwnd.0, lparam: 0 })),
                ]);
            }
        }
        (Call::Bring { .. }, true) => {
            steps.extend(changing.clone());
            steps.extend(arranged);
            steps.extend(yield_steps(active, hwnd));
            steps.extend(changing);
            steps.extend(taken(active, hwnd));
            steps.extend(drawn);
            steps.extend(changed);
        }
        (Call::Order { .. } | Call::Bring { .. } | Call::Activate | Call::Return | Call::Focus, _) => {
            steps.extend(changing);
            steps.extend(arranged);
            steps.extend(drawn);
            steps.extend(changed);
        }
    }
    steps.push(Step::Effect(Effect::Arranged));
    Ok(steps)
}
