//! 持ち主と持たれるウィンドウの組: 前へ出す Z 順の列、同じスレッドのウィンドウの間の活性の移り、SetActiveWindow。
//!
//! Windows 実機 (guest/wizshow.golden。前面でない活性の見えるポップアップ app、その下の隠れた main、その下の見える form):
//!
//! - 組を前へ出すときは、最後のエラーを 0 にして、WM_WINDOWPOSCHANGING を持たれる方から順に form・main・app へ送る。後ろの窓は、form は
//!   他のアプリのウィンドウ、他は一つ前のもの。旗は、前へ出すもの自身は SWP_NOSIZE | SWP_NOMOVE、他は SWP_NOACTIVATE も。
//! - 隠れた main の下から form を前へ出すと WM_WINDOWPOSCHANGED も送る。見せてからまだ描き直していなければその前に form と見える子孫の枠と
//!   背景を描き直し、描き終えていれば何も描かない (guest/wizlong.ja-golden)。
//! - 活性の移り: 失う側へ WM_NCACTIVATE (0、得る側)・WM_ACTIVATE (0、得る側)、Z 順の上の列、得る側へ WM_NCACTIVATE (前面でないので 0、
//!   失う側)・WM_ACTIVATE (1、失う側)。どちらのアプリも変わらないので WM_ACTIVATEAPP は送らない。組の一番上の form へ移るときは、もう
//!   並びが整っているので form への WM_WINDOWPOSCHANGING だけで、最後のエラーも変えない。
//! - 活性でないものを SetWindowPos で前へ出すと、前へ出す WM_WINDOWPOSCHANGING の列の後に、上の活性の移りの列を送る。

use crate::seq::Words;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::Reply;
use super::defproc::WM_ERASEBKGND;
use super::input::api::{OTHER_APP_WINDOW, own_window};
use super::input::{SWP_ZORDER, WM_ACTIVATE, WM_NCACTIVATE, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::Hwnd;

/// WM_NCPAINT。
const WM_NCPAINT: u32 = 0x0085;
/// SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE。
const SWP_ZORDER_QUIET: u32 = 0x0013;
/// 前へ出した WM_WINDOWPOSCHANGED の旗 (SWP_NOSIZE | SWP_NOMOVE | SWP_NOCLIENTSIZE | SWP_NOCLIENTMOVE)。
const SWP_RAISED: u32 = SWP_ZORDER | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;

/// `hwnd` の属する組を、持たれる方 (Z 順の上) から一番上の持ち主へ並べたもの。
///
/// # 契約
/// - 拒む: 持ち主が二つ以上のウィンドウを持てば `OwnedGroupBranches` (並びを測っていない)
/// - 後: 組の全てのウィンドウ。どのウィンドウの持ち主も次の要素で、最後の要素に持ち主は無い @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Vec<Hwnd>, User32Case>)]
fn group(user: &User, hwnd: Hwnd) -> Result<Vec<Hwnd>, User32Case> {
    let mut root = hwnd;
    while let Some(owner) = user.window(root.0).and_then(|window| super::family::owner(window.family)) {
        root = owner;
    }
    let mut chain = vec![root];
    while let Some((owned, more)) = super::family::owned(user, root) {
        if more {
            return Err(User32Case::OwnedGroupBranches);
        }
        chain.push(owned);
        root = owned;
    }
    chain.reverse();
    Ok(chain)
}

/// `root` が、`hwnd` から持ち主を辿った先のどれかか。
///
/// # 契約
/// - 後: 直の持ち主か、その持ち主を辿った先なら真 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Hwnd) -> bool)]
pub(super) fn above(user: &User, hwnd: Hwnd, root: Hwnd) -> bool {
    let mut at = hwnd;
    while let Some(owner) = user.window(at.0).and_then(|window| super::family::owner(window.family)) {
        if owner == root {
            return true;
        }
        at = owner;
    }
    false
}

/// Z 順の WM_WINDOWPOSCHANGING の旗: 前へ出すもの自身 (`target`) か、一緒に動く組の他のものか。
///
/// # 契約
/// - 後: 自身なら SWP_NOSIZE | SWP_NOMOVE、他は SWP_NOACTIVATE を足したもの @kani(user_group_flags)
#[must_use]
#[flux_rs::spec(fn(bool) -> u32{v: v == 3 || v == 19})]
const fn group_flags(target: bool) -> u32 {
    if target { SWP_ZORDER } else { SWP_ZORDER_QUIET }
}

/// 組 `chain` ([`group`]) を、`target` を前へ出すために並べ直す段 (`None` なら活性にしないで出す)。
///
/// # 契約
/// - 後: 最後のエラーを 0 にする段と、持たれる方から順の WM_WINDOWPOSCHANGING の段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 組はどの長さでも (順に送るだけ)
#[flux_rs::spec(fn(&[Hwnd], Option<Hwnd>) -> Vec<Step>)]
fn order_steps(chain: &[Hwnd], target: Option<Hwnd>) -> Vec<Step> {
    let mut steps = vec![Step::Succeed];
    let mut after = OTHER_APP_WINDOW;
    for hwnd in chain {
        steps.push(positioning(*hwnd, after, group_flags(Some(*hwnd) == target)));
        after = hwnd.0;
    }
    steps
}

/// `hwnd` への Z 順の WM_WINDOWPOSCHANGING の段 (後ろの窓 `after`、旗 `flags`)。
///
/// # 契約
/// - 後: 渡した値の段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, u32, u32) -> Step)]
pub(super) const fn positioning(hwnd: Hwnd, after: u32, flags: u32) -> Step {
    let place = WindowPos { hwnd, after, rect: [0; 4], flags };
    Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGING, wparam: Param::Value(0), lparam: Param::Pos(place), check: Check::Nothing })
}

/// 見える `hwnd` と見える子孫の枠と背景を、親から順に描く段 (WM_NCPAINT (1) と WM_ERASEBKGND)。
///
/// # 契約
/// - 後: `hwnd`、見える子孫 (深さ優先、Z 順の上から) の順の段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Vec<Step>)]
pub(super) fn paint_steps(user: &User, hwnd: Hwnd) -> Vec<Step> {
    let mut steps = Vec::new();
    let mut hidden = Vec::new();
    for next in core::iter::once(hwnd).chain(super::family::descendants(user, hwnd)) {
        let Some(window) = user.window(next.0) else { continue };
        let covered = matches!(window.family, super::Family::Child { parent, .. } if hidden.contains(&parent));
        if next != hwnd && (covered || !window.visible()) {
            hidden.push(next);
            continue;
        }
        steps.push(Step::Send(Send { hwnd: next, message: WM_NCPAINT, wparam: Param::Value(1), lparam: Param::Value(0), check: Check::FramePainted(next) }));
        steps.push(Step::Send(Send { hwnd: next, message: WM_ERASEBKGND, wparam: Param::Dc, lparam: Param::Value(0), check: Check::Erase(next) }));
    }
    steps
}

/// 同じスレッドの活性のウィンドウ `from` を非活性にする段 (得る側は `to`)。
///
/// # 契約
/// - 後: WM_NCACTIVATE (0。0 の答えは扱わない) と WM_ACTIVATE (0) @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> [Step; 2])]
pub(super) const fn yield_steps(from: Hwnd, to: Hwnd) -> [Step; 2] {
    let send = Send { hwnd: from, message: WM_NCACTIVATE, wparam: Param::Value(0), lparam: Param::Value(to.0), check: Check::ZeroUnsupported };
    [Step::Send(send), Step::Send(Send::values(from, Words { message: WM_ACTIVATE, wparam: 0, lparam: to.0 }))]
}

/// 同じスレッドの `from` から活性を受け取る `to` を、前面にしないまま活性にする段。
///
/// # 契約
/// - 後: 活性にし、WM_NCACTIVATE (0) と WM_ACTIVATE (1)、フォーカスが無ければ移す段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, Hwnd) -> [Step; 4])]
pub(super) const fn take_steps(from: Hwnd, to: Hwnd) -> [Step; 4] {
    [
        Step::Effect(Effect::ActivateInPlace(to)),
        Step::Send(Send::values(to, Words { message: WM_NCACTIVATE, wparam: 0, lparam: from.0 })),
        Step::Send(Send::values(to, Words { message: WM_ACTIVATE, wparam: 1, lparam: from.0 })),
        Step::FocusBeforePaint(to),
    ]
}

/// 呼んだスレッドの見えるトップレベルの、枠があってメニューの無いウィンドウか。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> bool)]
fn measured(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> bool {
    ctx.dll().window(hwnd.0).is_some_and(|window| {
        window.thread == ctx.thread() && window.visible() && window.menu.is_none() && window.role.guest_class() && super::family::listed(window.family) && window.window != window.client()
    })
}

/// 前面でない活性のウィンドウを、同じスレッドの `hwnd` が受け継げるか。
///
/// # 契約
/// - 拒む: 活性のウィンドウが無いか前面か、どちらかが測った形 ([`measured`]) でないか、別の組なら `ActivateOtherWindow`
/// - 後: 今の活性のウィンドウ @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<(Hwnd, Vec<Hwnd>), User32Case>)]
fn successor(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(Hwnd, Vec<Hwnd>), User32Case> {
    let activation = &ctx.dll().desktop.activation;
    let active = activation.active().filter(|_| activation.focused() && activation.behind()).ok_or(User32Case::ActivateOtherWindow)?;
    let chain = group(ctx.dll(), hwnd)?;
    if measured(ctx, active) && measured(ctx, hwnd) && chain.contains(&active) { Ok((active, chain)) } else { Err(User32Case::ActivateOtherWindow) }
}

/// 組 `chain` の見えるウィンドウが、もう Z 順の前に組の並びのまま並んでいるか。
///
/// # 契約
/// - 拒む: 組の見えるウィンドウの間か前に他の見えるウィンドウがあれば `None` (並べ替えの列を測っていない)
/// - 後: 隠れた持ち主の下に置いたままのフォームがあれば `Some(false)`、他は `Some(true)` @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: 組はどの長さでも (比べるだけ)
#[flux_rs::spec(fn(&User, &[Hwnd]) -> Option<bool>)]
fn in_order(user: &User, chain: &[Hwnd]) -> Option<bool> {
    let mut front = user.desktop.stack.front_first().iter().filter(|hwnd| user.window(hwnd.0).is_some_and(super::Window::visible));
    for hwnd in chain {
        if user.window(hwnd.0).is_some_and(super::Window::visible) && front.next() != Some(hwnd) {
            return None;
        }
    }
    Some(!user.desktop.under_owner.is_some_and(|under| chain.contains(&under)))
}

/// 前面でない活性のウィンドウ `active` から、同じ組 `chain` の `target` へ活性を移す段。
///
/// # 契約
/// - 後: このファイルの頭の活性の移りの段 @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(&[Hwnd], Hwnd, Hwnd) -> Vec<Step>)]
fn activate_steps(chain: &[Hwnd], active: Hwnd, target: Hwnd) -> Vec<Step> {
    let mut steps = yield_steps(active, target).to_vec();
    steps.extend(ahead_steps(chain, target));
    steps.extend(take_steps(active, target));
    steps
}

/// もう並びの整った組 `chain` の、活性でない `target` を前へ出す WM_WINDOWPOSCHANGING の段。
///
/// # 契約
/// - 後: 組の一番上のものなら自身への段だけ (最後のエラーは変えない)、他は [`order_steps`] @test(sake::guests wizshow::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (写すだけ)
#[flux_rs::spec(fn(&[Hwnd], Hwnd) -> Vec<Step>)]
fn ahead_steps(chain: &[Hwnd], target: Hwnd) -> Vec<Step> {
    if chain.first() == Some(&target) { vec![positioning(target, OTHER_APP_WINDOW, SWP_ZORDER)] } else { order_steps(chain, Some(target)) }
}

/// `SetActiveWindow(hwnd)`。
///
/// # 契約
/// - 拒む: 無いウィンドウか別のスレッドのウィンドウ、もう活性のウィンドウの他は、[`successor`] の拒む形か、組の並びが整っていなければ `End`
/// - 後: もう活性なら何も送らず、最後のエラーも変えずに自身を返す。同じ組の他のウィンドウからは [`activate_steps`] の列を始めて、前の活性のウィンドウを返す @test(sake::guests wizshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
pub(super) fn set_active_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    let hwnd = hwnd.0;
    const API: &str = "SetActiveWindow";
    let thread = ctx.thread();
    own_window(ctx, API, hwnd)?;
    let target = Hwnd(hwnd);
    if ctx.dll().desktop.activation.active() == Some(target) {
        return Ok(Reply::Return(hwnd));
    }
    if let Some(active) = ctx.dll().desktop.activation.active()
        && crate::input::front::applies(ctx.dll(), target)
    {
        return crate::input::front::start(ctx, API, target, crate::input::front::Call::Activate, Done::Value(active.0));
    }
    let (active, chain) = successor(ctx, target).map_err(|case| unsupported(API, case))?;
    if in_order(ctx.dll(), &chain) != Some(true) {
        return Err(unsupported(API, User32Case::ActivateOtherWindow));
    }
    seq::run(ctx, thread, activate_steps(&chain, active, target), Done::Value(active.0))
}

/// 隠れた持ち主の下から前へ出すフォーム `hwnd` を描き直すか。
///
/// # 契約
/// - 拒む: フォームの描き直しは済んでいて、見える子孫の描き直しだけが残っていれば `None` (測っていない)
/// - 後: 見せてからまだ描き直していなければ真 @test(sake::guests wizshow::the_default_host_matches_windows)。フォームも見える子孫も描き終えていれば偽 @test(sake::wizard wizlong_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<bool>)]
fn repaints(user: &User, hwnd: Hwnd) -> Option<bool> {
    let waiting = core::iter::once(hwnd).chain(super::family::descendants(user, hwnd)).find(|at| user.window(at.0).is_some_and(|window| !window.update.is_empty()) && super::family::shown(user, *at));
    match waiting {
        None => Some(false),
        Some(at) if at == hwnd => Some(true),
        Some(_) => None,
    }
}

/// 前面でない組の見えるウィンドウ `hwnd` を前へ出す (SetWindowPos の HWND_TOP と SWP_NOSIZE | SWP_NOMOVE、`quiet` なら SWP_NOACTIVATE も)。
///
/// # 契約
/// - 拒む: 組が一つだけのウィンドウか、[`successor`] の拒む形か、活性でないものを SWP_NOACTIVATE で出すか、並びの変わる形が、組の一番上の活性のフォームを SWP_NOACTIVATE なしで出すもの以外なら `End`
/// - 後: 活性のものは組の全てへ WM_WINDOWPOSCHANGING を送る。並びが変わるなら [`repaints`] のときだけフォームと見える子孫の全体を描き直し、WM_WINDOWPOSCHANGED も送る。活性でないものは [`ahead_steps`] の後に [`activate_steps`]。どれも TRUE @test(sake::guests wizshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, bool) -> Result<Reply, End>)]
pub(super) fn bring_to_top(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, quiet: bool) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.thread();
    let refused = unsupported(API, User32Case::OtherZOrder);
    let Ok((active, chain)) = successor(ctx, hwnd) else { return Err(refused) };
    if chain.len() < 2 {
        return Err(refused);
    }
    let Some(ordered) = in_order(ctx.dll(), &chain) else { return Err(refused) };
    let steps = if ordered && active == hwnd {
        order_steps(&chain, if quiet { None } else { Some(hwnd) })
    } else if quiet {
        return Err(refused);
    } else if ordered {
        let mut steps = ahead_steps(&chain, hwnd);
        steps.extend(activate_steps(&chain, active, hwnd));
        steps
    } else if active == hwnd && chain.first() == Some(&hwnd) {
        let mut steps = order_steps(&chain, Some(hwnd));
        steps.push(Step::Effect(Effect::Raise(hwnd)));
        if repaints(ctx.dll(), hwnd).ok_or(refused)? {
            steps.push(Step::Effect(Effect::Invalidate(hwnd)));
            steps.extend(paint_steps(ctx.dll(), hwnd));
        }
        steps.push(Step::Send(Send { hwnd, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: Param::Placed { hwnd, after: OTHER_APP_WINDOW, flags: SWP_RAISED }, check: Check::Nothing }));
        steps
    } else {
        return Err(refused);
    };
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 隠れたフォーム `form` を見せるとき、その組の活性の、前面でないポップアップ。
///
/// # 契約
/// - 拒む: 活性のウィンドウが前面か、測った形 ([`measured`]) でないか、フォームの組の一番上の持ち主でなければ `ShowFramedForegroundElsewhere`
/// - 後: 活性のウィンドウ。無ければ `None` @test(sake::guests wizshow::the_default_host_matches_windows) @test(sake::guests ownedform::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<User>, Hwnd) -> Result<Option<Hwnd>, User32Case>)]
pub(super) fn active_root(ctx: &Ctx<'_, '_, User>, form: Hwnd) -> Result<Option<Hwnd>, User32Case> {
    let activation = &ctx.dll().desktop.activation;
    let Some(active) = activation.active() else { return Ok(None) };
    let chain = group(ctx.dll(), form)?;
    if activation.behind() && measured(ctx, active) && chain.last() == Some(&active) { Ok(Some(active)) } else { Err(User32Case::ShowFramedForegroundElsewhere) }
}

#[cfg(kani)]
mod proofs;
