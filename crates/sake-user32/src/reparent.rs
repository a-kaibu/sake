//! SetParent: 子のウィンドウの親を、同じスレッドのゲストのウィンドウの間で付け替える。
//!
//! Windows 実機 (guest/reparent.golden): 見える子は先に隠し、後ろの窓 0 の WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOZORDER) と
//! WM_CHILDACTIVATE を送り、親が替われば子の並びの先頭へ移して親のクライアントからの位置を保ち、画面の上の長方形が動けば WM_WINDOWPOSCHANGED を送る。
//! 隠した子はその後で見せ直す。前と次の親がどちらも隠れていれば、描き直しはせず WM_SHOWWINDOW だけを送る (guest/rebar.golden)。親が NULL の最上位のウィンドウは [`top`]。返り値は前の親で、最後のエラーは変えない。自分自身か子孫を親にすると、ERROR_INVALID_PARAMETER で
//! NULL を返す。

use sake_num::{Absent, OrAbsent};
use sake_user32_core::mapping::translated;
use crate::seq::Words;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, WinError, state};
use sake_gdi32::windowed::WindowSurfaces;

mod top;

use crate::cases::User32Case;
use crate::child::shift::WM_CHILDACTIVATE;
use crate::input::api::WM_SHOWWINDOW;
use crate::child::{self, Drawing};
use crate::family::{self, Family};
use sake_user32_core::offscreen::delta;
use sake_user32_core::rects::offset;
use crate::Point;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};
use crate::Role;

/// WM_WINDOWPOSCHANGING・WM_WINDOWPOSCHANGED。
use sake_user32_core::wm::WM_WINDOWPOSCHANGING;
use sake_user32_core::wm::WM_WINDOWPOSCHANGED;
/// SWP_NOSIZE | SWP_NOZORDER。
const MOVING_FLAGS: u32 = 0x0005;
/// [`MOVING_FLAGS`] と SWP_NOREDRAW | SWP_NOCLIENTSIZE。
const MOVED_FLAGS: u32 = 0x080D;
/// WS_VISIBLE。
const WS_VISIBLE: u32 = 0x1000_0000;

/// `hwnd` が `ancestor` 自身かその子孫か。
///
/// # 契約
/// - 後: 親を辿って `ancestor` に着けば真 @test(sake::guests reparent::the_default_host_matches_windows)
fn within(user: &User, hwnd: Hwnd, ancestor: Hwnd) -> bool {
    let mut at = hwnd;
    // 子の木に輪は無いので、ウィンドウの数だけ辿れば一番上に着く。
    for _ in 0..=user.windows.len() {
        if at == ancestor {
            return true;
        }
        match user.windows.get(&at).map(|window| window.family) {
            Some(Family::Child { parent, .. }) => at = parent,
            Some(Family::Top | Family::Owned { .. }) | None => return false,
        }
    }
    false
}

/// [`Effect::Reparent`]: 子 `hwnd` を `parent` の子の並びの先頭へ移し、親のクライアントからの位置を保つ。途中で壊されたら何もしない。
///
/// # 契約
/// - 拒む: 動かした座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: 前の親か最上位の並びから外れ、次の親の先頭の子になる。子の様式の持ち主のあるウィンドウは持ち主を覚える @test(sake::guests reparent::the_default_host_matches_windows) @test(sake::guests restylechild::the_default_host_matches_windows)
/// - 失敗: 変えうる user, surfaces — 置き直せない
pub(crate) fn moved(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd, parent: Hwnd) -> Result<(), End> {
    let Some(window) = user.windows.get(&hwnd) else { return Ok(()) };
    let (old, id, owner) = match window.family {
        Family::Child { parent, id } => (Some(parent), id, None),
        Family::Owned { owner } => (None, 0, Some(owner)),
        Family::Top => return Ok(()),
    };
    let (rect, client) = (window.window, window.client());
    let corner = family::relative(user, window.family, rect).ok_or(state("子の親が無い"))?;
    let Some(origin) = family::origin(user, Family::Child { parent, id }) else { return Ok(()) };
    let Point { x: dx, y: dy } = rect.to_client(translated(origin, corner));
    if let Some(former) = old.and_then(|old| user.windows.get_mut(old)) {
        former.children.retain(|child| *child != hwnd);
    }
    if let Some(owner) = owner {
        // 最上位の並びと持ち主の最後のポップアップから外し、持ち主は覚えておく。
        user.desktop.stack.remove(hwnd);
        user.desktop.popups.forget(hwnd, Some(owner));
        if let Some(window) = user.windows.get_mut(hwnd) {
            window.kept_owner = Some(owner);
        }
    }
    if let Some(next) = user.windows.get_mut(parent) {
        next.children.insert(0, hwnd);
    }
    if let Some(window) = user.windows.get_mut(hwnd) {
        window.family = Family::Child { parent, id };
    }
    surfaces.adopt(hwnd, parent);
    user.windows.place(surfaces, hwnd, offset(rect, Point { x: dx, y: dy }), offset(client, Point { x: dx, y: dy })).ok_or(state("付け替えた子を置けない"))
}

/// SetParent。
///
/// # 契約
/// - 拒む: ゲストのクラスの子のウィンドウか、持ち主の子にする隠れたダイアログでないもの、フォーカスのあるゲストのクラスの子、[`top::unparent`] の拒む形の最上位のウィンドウ、子でないウィンドウを親にする組み合わせ、別のスレッドの親、持ち主でない親にする子の様式の持ち主のあるウィンドウか見えるそれ、
///   前と次の親の片方だけが隠れているか、見える子で前か次の親が WS_CLIPCHILDREN なら `End`
/// - 後: このモジュールの初めに書いた列を始め、前の親を返す @test(sake::guests reparent::the_default_host_matches_windows) @test(sake::guests dlgadopt::the_default_host_matches_windows)
pub(crate) fn set_parent(ctx: &mut Ctx<'_, '_, User>, (child, parent): (Hwnd, Hwnd)) -> Result<Reply, End> {
    const API: &str = "SetParent";
    let refused = || unsupported(API, User32Case::OtherReparent);
    let thread = ctx.thread();
    crate::input::api::own_window(ctx, API, child.0)?;
    if parent.0 == 0 {
        return top::unparent(ctx, child);
    }
    crate::input::api::own_window(ctx, API, parent.0)?;
    let user = ctx.dll();
    if within(user, parent, child) {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return Ok(Reply::Return(0));
    }
    let window = user.window(child.0).ok_or(state("付け替える子が無い"))?;
    // 子の様式にしただけのウィンドウ (持ち主のある最上位) は、隠れたまま持ち主の子にする形だけを測った (guest/restylechild.golden)。
    let (old, id) = match window.family {
        Family::Child { parent, id } => (Some(parent), id),
        Family::Owned { owner } if owner == parent && window.style & (family::WS_CHILD | WS_VISIBLE) == family::WS_CHILD => (None, 0),
        Family::Owned { .. } | Family::Top => return Err(refused()),
    };
    if user.window(parent.0).is_none() {
        return Err(state("次の親が無い"));
    }
    // 持ち主の子にする隠れたダイアログは、中にフォーカスがあってもそのまま移り、フォーカスは動かない (Windows 実機
    // guest/dlgadopt.golden)。
    let movable = match (user.roles.of(child), window.family) {
        (Role::Dialog(_), Family::Owned { .. }) => true,
        (role, _) => role.guest_class() && !family::holds_focus(user, child),
    };
    if !movable || !user.roles.of(parent).guest_class() {
        return Err(refused());
    }
    let visible = window.style & WS_VISIBLE != 0;
    let clear = |at: Hwnd| user.windows.shown(at) && !child::clips_children(user, at) && !user.iconics.minimized(at);
    // 描き直しを測ったのは、前と次の親の両方が見えるときと、両方が隠れているとき。
    let drawn = match (old.is_some_and(|old| user.windows.shown(old)), user.windows.shown(parent)) {
        (false, false) => false,
        (true, true) if !visible || (matches!(old, Some(at) if clear(at)) && clear(parent)) => true,
        (true | false, true) | (true, false) => return Err(refused()),
    };
    let before = child::spot(user, child)?;
    let [x, y, width, height] = before.place;
    let place = |message, rect, flags| {
        Step::Send(Send { hwnd: child, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd: child, after: 0, rect, flags }), check: Check::Nothing })
    };
    let show = |shown: bool| Step::Send(Send::values(child, Words { message: WM_SHOWWINDOW, wparam: u32::from(shown), lparam: 0 }));
    let mut steps = match (visible, drawn) {
        (true, true) => child::conceal_steps(child, old.ok_or(state("隠す子の親が無い"))?, before),
        (true, false) => vec![show(false), Step::Effect(Effect::HideChild(child))],
        (false, _) => Vec::new(),
    };
    steps.extend([place(WM_WINDOWPOSCHANGING, [x, y, 0, 0], MOVING_FLAGS), Step::Send(Send::values(child, Words { message: WM_CHILDACTIVATE, wparam: 0, lparam: 0 }))]);
    let mut after = before;
    if old != Some(parent) {
        let origin = family::origin(user, Family::Child { parent, id }).ok_or(state("次の親が無い"))?;
        after.rect = offset(before.rect, delta(before.rect, translated(origin, Point { x, y })));
        steps.push(Step::Effect(Effect::Reparent { hwnd: child, parent }));
        // 画面の上の長方形が動かなければ WM_WINDOWPOSCHANGED は来ない (guest/rebar6.golden の版 6 の帯)。
        if after.rect != before.rect {
            steps.push(place(WM_WINDOWPOSCHANGED, [x, y, width, height], MOVED_FLAGS));
        }
    }
    match (visible, drawn) {
        (true, true) => steps.extend(child::reveal_steps(child, parent, after, Drawing::Later)),
        (true, false) => steps.extend([show(true), Step::Effect(Effect::ShowChild(child))]),
        (false, _) => {}
    }
    // 中にフォーカスのあるダイアログを持ち主の子にすると、送り終えた後の最後のエラーが 0 になる。フォーカスが外にあれば
    // 変わらない (Windows 実機 guest/dlgadopt.golden)。
    if matches!((user.roles.of(child), window.family), (Role::Dialog(_), Family::Owned { .. })) && family::holds_focus(user, child) {
        steps.push(Step::Succeed);
    }
    seq::run(ctx, thread, steps, Done::Value(old.absent(Absent::Unset, Hwnd(sake_user32_core::window::DESKTOP)).0))
}
