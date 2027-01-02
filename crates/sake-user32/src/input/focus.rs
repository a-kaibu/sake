//! フォーカスと活性のウィンドウの API (SetFocus・GetFocus・GetActiveWindow)。

use crate::seq::Words;
use sake::end::End;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake_user32_core::focus::Focus;
use sake_user32_core::setfocus::{Focusing, Move};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use core::fmt::Debug;
use sake_save::Save;
use sake::win::ctx::Ctx;
use crate::input::api::{OTHER_APP_WINDOW, take_activation};
use crate::input::{self, WM_ACTIVATE, WM_ACTIVATEAPP, WM_NCACTIVATE, WM_WINDOWPOSCHANGING};
use crate::seq::{self, Done, Effect, Param, Send, Step, Check, WindowPos};
use crate::group::{order_steps, positioning, yield_steps};
use crate::{Hwnd, User};

pub(crate) mod hidden;

/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE (持ち主のあるダイアログを活性にするとき持ち主が受ける WM_WINDOWPOSCHANGING の旗)。
const SWP_OWNER_RAISE: u32 = 0x0013;

/// SetFocus の借りる状態。
pub(crate) fn focusing<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Focusing<'a> {
    let (thread, user) = (ctx.thread(), ctx.dll());
    let focus = user.queues.get(&thread).and_then(|queue| queue.focus.hwnd());
    Focusing { windows: &user.windows, iconics: &user.iconics, thread, focus, active: user.desktop.activation.active() }
}

impl Carry<User> for Move {
    /// # 契約
    /// - 拒む: [`activate_hidden`] の拒むものなら `End`
    /// - 後: 待ち行列を作るか、フォーカスを外す・移す・活性にする列を始める @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests nullfocus::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 呼んだスレッドの待ち行列を作った後で拒む
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let thread = ctx.at().thread;
        let reply = match self {
            Move::Queue => {
                crate::msg::ensure_queue_in(ctx, thread)?;
                return Ok(Carried::Now((), keep));
            }
            Move::Release => {
                crate::msg::ensure_queue_in(ctx, thread)?;
                seq::release(ctx, thread)?
            }
            Move::Within { hwnd } => seq::refocus(ctx, thread, hwnd)?,
            Move::Activate { top, hwnd } => activate(ctx, top, hwnd)?,
        };
        Ok(Carried::Later(reply))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("SetFocus は頼みから戻らない"))
    }
}

/// 先に `top` を活性にしてから `hwnd` へフォーカスを移す列。
fn activate(ctx: &mut Ctx<'_, '_, User>, top: Hwnd, hwnd: Hwnd) -> Result<Reply, End> {
    const API: &str = "SetFocus";
    if super::front::applies(ctx.dll(), top) {
        return super::front::start(ctx, API, top, super::front::Call::Focus, Done::Value(hwnd.0));
    }
    let then = Done::Refocus(hwnd);
    if let Some(pair) = pair(ctx.dll(), top) {
        return take_over(ctx, pair, then);
    }
    match (held_by_owner(ctx.dll(), top), hidden::shape(ctx.dll(), top)) {
        (Some(owner), _) => take_from_owner(ctx, Takeover { owner, popup: top }, then),
        (None, Some(shape)) => hidden::start(ctx, shape, then),
        (None, None) => activate_hidden(ctx, top, (None, Behind::OtherApp), then),
    }
}

/// 持ち主とその持つポップアップの一方から他方へ、活性を移す組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pair {
    /// 持ち主つきのポップアップ (並びで手前)。
    popup: Hwnd,
    /// 持ち主。
    owner: Hwnd,
    /// いま活性の方。
    from: Hwnd,
    /// 活性にする方。
    to: Hwnd,
}

/// `to` と前面の活性のウィンドウが持ち主と持つポップアップの組で、見える最上位のウィンドウがその二つだけなら、その組。
///
/// # 契約
/// - 後: 上の形なら組、他は `None` @test(sake::guests setfocusowner::the_default_host_matches_windows) @test(sake::guests setfocuspopup::the_default_host_matches_windows)
fn pair(user: &User, to: Hwnd) -> Option<Pair> {
    let activation = &user.desktop.activation;
    let from = activation.active().filter(|_| activation.focused() && !activation.behind())?;
    let owner_of = |hwnd: Hwnd| user.window(hwnd.0).filter(|window| window.visible()).map(|window| crate::family::owner(window.family));
    let (popup, owner) = match (owner_of(from)?, owner_of(to)?) {
        (Some(owner), None) if owner == to => (from, to),
        (None, Some(owner)) if owner == from => (to, from),
        _ => return None,
    };
    let alone = user.windows.iter().all(|(hwnd, window)| *hwnd == popup || *hwnd == owner || !window.visible() || !crate::family::listed(window.family));
    alone.then_some(Pair { popup, owner, from, to })
}

/// 組の活性の方を非活性にし、持たれる方から順の WM_WINDOWPOSCHANGING の後で相手を活性にする。活性にした方の DefWindowProc が WM_ACTIVATE で
/// フォーカスを当てた後で、続き `then` (SetFocus の相手へのフォーカス) へ進む (Windows 実機 guest/setfocusowner.golden・setfocuspopup.golden)。
///
/// # 契約
/// - 後: 上の列を始め、終われば `then` @test(sake::guests setfocusowner::the_default_host_matches_windows) @test(sake::guests setfocuspopup::the_default_host_matches_windows)
fn take_over(ctx: &mut Ctx<'_, '_, User>, Pair { popup, owner, from, to }: Pair, then: Done) -> Result<Reply, End> {
    let mut steps = yield_steps(from, to).to_vec();
    if to == popup {
        steps.extend(raise_popup(popup, owner));
    } else {
        steps.extend(order_steps(&[popup, owner], Some(to)));
    }
    steps.extend([
        Step::Effect(Effect::Activate(to)),
        Step::Send(Send::values(to, Words { message: WM_NCACTIVATE, wparam: 1, lparam: from.0 })),
        Step::Send(Send::values(to, Words { message: WM_ACTIVATE, wparam: 1, lparam: from.0 })),
    ]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, then)
}

/// 持ち主つきのポップアップ `popup` を持ち主 `owner` より手前の活性にする並びの段 (guest/setfocuspopup.golden)。
///
/// # 契約
/// - 後: ポップアップの WM_WINDOWPOSCHANGING、最後のエラーを 0 にする段、持ち主の WM_WINDOWPOSCHANGING、ポップアップの今の長方形の WM_WINDOWPOSCHANGED の段 @test(sake::guests setfocuspopup::the_default_host_matches_windows)
#[must_use]
#[flux_rs::spec(fn(Hwnd, Hwnd) -> Vec<Step>)]
fn raise_popup(popup: Hwnd, owner: Hwnd) -> Vec<Step> {
    let changed = Param::Placed { hwnd: popup, after: OTHER_APP_WINDOW, flags: input::SWP_ZORDER_CHANGED };
    vec![
        positioning(popup, OTHER_APP_WINDOW, input::SWP_ZORDER),
        Step::Succeed,
        positioning(owner, OTHER_APP_WINDOW, SWP_OWNER_RAISE),
        Step::Send(Send { hwnd: popup, message: input::WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: changed, check: Check::Nothing }),
    ]
}

/// 隠れた `top` を活性にする手順と、その WM_NCACTIVATE の wparam。前面へ来るかは、測った二つの Windows で違う
/// (guest/hidfocus.ja-golden・hidfocus.golden)。最後の入力を受けたプロセスは、どちらでも前面へ来る (guest/dlgstart.golden)。
///
/// # 契約
/// - 後: 最後の入力を受けたプロセスでない西欧語の実行は前面へ来ないで 0、他は前面へ来て 1 @test(sake::guests hidowner::the_default_host_matches_windows)
fn arrival(ctx: &Ctx<'_, '_, User>, top: Hwnd) -> (Effect, u32) {
    let sent = ctx.dll().desktop.sender == Some(ctx.core().process);
    match ctx.core().code_page {
        CodePage::Western if !sent => (Effect::ActivateBehind(top), 0),
        CodePage::Japanese | CodePage::Western => (Effect::Activate(top), 1),
    }
}

/// 隠れた `top` の持ち主が活性で、見える最上位のウィンドウがその持ち主だけなら、持ち主。
///
/// # 契約
/// - 後: 上の形なら持ち主、他は `None` @test(sake::guests hidowner::the_default_host_matches_windows)
fn held_by_owner(user: &User, top: Hwnd) -> Option<Hwnd> {
    let activation = &user.desktop.activation;
    let active = activation.active().filter(|_| activation.focused() && activation.coming().is_none())?;
    let popup = user.window(top.0).filter(|window| !window.visible())?;
    let owner = crate::family::owner(popup.family).filter(|owner| *owner == active)?;
    let alone = user.windows.iter().all(|(hwnd, window)| *hwnd == owner || !window.visible() || !crate::family::listed(window.family));
    alone.then_some(owner)
}

/// 活性の持ち主 `owner` から、その持つ隠れたポップアップ `popup` へ活性を移す組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Takeover {
    owner: Hwnd,
    popup: Hwnd,
}

/// 持ち主を非活性にし、持たれるポップアップだけの WM_WINDOWPOSCHANGING の後で活性にする。WM_ACTIVATEAPP は届かない
/// (Windows 実機 guest/hidowner.golden、comctl32 の持ち主のあるプロパティシートの記録)。
///
/// # 契約
/// - 後: 上の列を始め、終われば `then` @test(sake::guests hidowner::the_default_host_matches_windows)
fn take_from_owner(ctx: &mut Ctx<'_, '_, User>, Takeover { owner, popup }: Takeover, then: Done) -> Result<Reply, End> {
    let (activate, front) = arrival(ctx, popup);
    let mut steps = vec![Step::Succeed];
    steps.extend(yield_steps(owner, popup));
    steps.extend([
        positioning(popup, OTHER_APP_WINDOW, input::SWP_ZORDER),
        Step::Effect(activate),
        Step::Send(Send::values(popup, Words { message: WM_NCACTIVATE, wparam: front, lparam: owner.0 })),
        Step::Send(Send::values(popup, Words { message: WM_ACTIVATE, wparam: 1, lparam: owner.0 })),
    ]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, then)
}

/// 隠れた活性でないウィンドウ `top` を活性にしてから、続き `then` へ進む (SetFocus と、隠れたモードレスのダイアログの最初のフォーカス)。
/// `owner` はダイアログの持ち主 (隠れた持ち主だけ)。
///
/// 並びの中で `top` を置く所 (WM_WINDOWPOSCHANGING の hwndInsertAfter)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Behind {
    /// 前面のアプリのウィンドウの後ろ。
    OtherApp,
    /// `top` の持つ、スレッドの既定の IME のウィンドウの後ろ (持たれるウィンドウは持ち主の上に居る。持ち主の無いダイアログを
    /// DialogBoxParam が見せる形、guest/dlgplain.golden の after.ime)。
    ImeWindow,
}

impl Behind {
    fn hwnd(self, ctx: &mut Ctx<'_, '_, User>) -> Result<u32, End> {
        match self {
            Self::OtherApp => Ok(OTHER_APP_WINDOW),
            Self::ImeWindow => {
                let thread = ctx.thread();
                let ime = crate::imewnd::default_window(ctx.dll_mut(), thread).map_err(End::Limit)?;
                ime.map(|hwnd| hwnd.0).ok_or(unsupported("SetFocus", User32Case::OtherZOrder))
            }
        }
    }
}

/// Windows 実機の順: 最後のエラーを 0 にし、WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOMOVE、後ろは `behind`)・
/// WM_ACTIVATEAPP・WM_NCACTIVATE (日本語の Windows か、最後の入力を受けたプロセスでは前面になって 1、他では他のアプリが前面のままで 0)・WM_ACTIVATE の後で `then` へ進む (SetFocus はフォーカスを移す)。DefWindowProcA は WM_ACTIVATE で `top` へフォーカスを当てる
/// (`top` から `focus` へ移る) が、DefDlgProcA は当てない (フォーカスの無いところから移る。guest/dlgheld.golden)。`top` は
/// 作ったときから並びの先頭にいるので、WM_WINDOWPOSCHANGED は届かない。
///
/// # 契約
/// - 拒む: `top` か他のウィンドウが見えるか、他のアプリが前面か、[`take_activation`] の拒むものなら `End`
/// - 後: 上の列を始め、終われば `then` @test(sake::guests hidfocus::the_default_host_matches_windows) @test(sake::guests dlgmodeless::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, (Option<Hwnd>, Behind), Done) -> Result<Reply, End>)]
pub(crate) fn activate_hidden(ctx: &mut Ctx<'_, '_, User>, top: Hwnd, (owner, behind): (Option<Hwnd>, Behind), then: Done) -> Result<Reply, End> {
    let mut steps = vec![Step::Succeed];
    steps.extend(activation(ctx, top, (owner, behind))?);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, then)
}

/// [`activate_hidden`] が送る、隠れた `top` を活性にする段。
///
/// # 契約
/// - 拒む: [`activate_hidden`] の拒むもの
/// - 後: 上の順の段 @test(sake::guests hidfocus::the_default_host_matches_windows) @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn activation(ctx: &mut Ctx<'_, '_, User>, top: Hwnd, (owner, behind): (Option<Hwnd>, Behind)) -> Result<Vec<Step>, End> {
    const API: &str = "SetFocus";
    if ctx.dll().windows.values().any(|window| crate::family::listed(window.family) && window.visible()) {
        return Err(unsupported(API, User32Case::InactiveAmongShown));
    }
    if !ctx.dll().desktop.activation.focused() {
        return Err(unsupported(API, User32Case::ShowForegroundElsewhere));
    }
    let previous = take_activation(ctx, API, top)?;
    let after = behind.hwnd(ctx)?;
    let (activate, front) = arrival(ctx, top);
    let send = |message, wparam, lparam| Step::Send(Send { hwnd: top, message, wparam, lparam, check: Check::Nothing });
    let mut steps = vec![
        send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: top, after, rect: [0; 4], flags: input::SWP_ZORDER })),
        Step::Effect(activate),
        send(WM_ACTIVATEAPP, Param::Value(1), Param::Value(previous)),
        send(WM_NCACTIVATE, Param::Value(front), Param::Value(0)),
        send(WM_ACTIVATE, Param::Value(1), Param::Value(0)),
    ];
    // 持ち主のあるダイアログを活性にすると、持ち主も WM_WINDOWPOSCHANGING と WM_ACTIVATEAPP を受ける (guest/dlgownedless.golden)。
    if let Some(owner) = owner {
        let pos = Param::Pos(WindowPos { hwnd: owner, after: OTHER_APP_WINDOW, rect: [0; 4], flags: SWP_OWNER_RAISE });
        steps.insert(1, Step::Send(Send { hwnd: owner, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: pos, check: Check::Nothing }));
        steps.insert(4, Step::Send(Send::values(owner, Words { message: WM_ACTIVATEAPP, wparam: 1, lparam: previous })));
    }
    Ok(steps)
}

/// 呼んだスレッドのフォーカス (GetFocus が読む)。
pub(crate) fn keyboard(ctx: &Ctx<'_, '_, User>) -> Focus {
    ctx.dll().queues.get(&ctx.thread()).map_or_default(|queue| queue.focus)
}
