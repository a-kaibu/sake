//! SetParent: 子のウィンドウの親を、同じスレッドのゲストのウィンドウの間で付け替える。
//!
//! Windows 実機 (guest/reparent.golden): 見える子は先に隠し、後ろの窓 0 の WM_WINDOWPOSCHANGING (SWP_NOSIZE | SWP_NOZORDER) と
//! WM_CHILDACTIVATE を送り、親が替われば子の並びの先頭へ移して親のクライアントからの位置を保ち、WM_WINDOWPOSCHANGED を送る。
//! 隠した子はその後で見せ直す。返り値は前の親で、最後のエラーは変えない。自分自身か子孫を親にすると、ERROR_INVALID_PARAMETER で
//! NULL を返す。

use sake::end::End;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, WinError, state};
use sake_gdi32::windowed::WindowSurfaces;

use crate::cases::User32Case;
use crate::child::shift::WM_CHILDACTIVATE;
use crate::child::{self, Drawing};
use crate::family::{self, Family};
use crate::place::shifted;
use crate::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use crate::{Hwnd, User};

/// WM_WINDOWPOSCHANGING・WM_WINDOWPOSCHANGED。
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux は親を辿る繰り返しで内部の誤りになるので、本体は信じる。
#[flux_rs::trusted]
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
/// - 後: 前の親の並びから外れ、次の親の先頭の子になる @test(sake::guests reparent::the_default_host_matches_windows)
/// - 変える: user, surfaces
/// - 失敗: 変えうる user, surfaces — 置き直せない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
// Flux はウィンドウの表の参照の組み合わせで内部の誤りになるので、本体は信じる。
#[flux_rs::trusted]
pub(crate) fn moved(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd, parent: Hwnd) -> Result<(), End> {
    let Some(window) = user.windows.get(&hwnd) else { return Ok(()) };
    let Family::Child { parent: old, id } = window.family else { return Ok(()) };
    let (rect, client) = (window.window, window.client());
    let corner = family::relative(user, window.family, rect).ok_or(state("子の親が無い"))?;
    let Some(origin) = family::origin(user, Family::Child { parent, id }) else { return Ok(()) };
    let (dx, dy) = (origin.x.wrapping_add(corner.x).wrapping_sub(rect.left), origin.y.wrapping_add(corner.y).wrapping_sub(rect.top));
    if let Some(former) = user.windows.get_mut(old) {
        former.children.retain(|child| *child != hwnd);
    }
    if let Some(next) = user.windows.get_mut(parent) {
        next.children.insert(0, hwnd);
    }
    if let Some(window) = user.windows.get_mut(hwnd) {
        window.family = Family::Child { parent, id };
    }
    user.place(surfaces, hwnd, shifted(rect, dx, dy), shifted(client, dx, dy)).ok_or(state("付け替えた子を置けない"))
}

/// SetParent。
///
/// # 契約
/// - 拒む: 子の無いゲストのクラスの子のウィンドウでないもの、フォーカスのある子、親が NULL か子でない組み合わせ、別のスレッドの親、
///   見える子で前か次の親が見えないか WS_CLIPCHILDREN なら `End`
/// - 後: このモジュールの初めに書いた列を始め、前の親を返す @test(sake::guests reparent::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
// Flux はウィンドウの表の参照の組み合わせで内部の誤りになるので、本体は信じる。
#[flux_rs::trusted]
pub(crate) fn set_parent(ctx: &mut Ctx<'_, '_, User>, (child, parent): (Hwnd, Hwnd)) -> Result<Reply, End> {
    const API: &str = "SetParent";
    let refused = || unsupported(API, User32Case::OtherReparent);
    let thread = ctx.thread();
    crate::input::api::own_window(ctx, API, child.0)?;
    if parent.0 == 0 {
        return Err(refused());
    }
    crate::input::api::own_window(ctx, API, parent.0)?;
    let user = ctx.dll();
    if within(user, parent, child) {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return Ok(Reply::Return(0));
    }
    let window = user.window(child.0).ok_or(state("付け替える子が無い"))?;
    let Family::Child { parent: old, id } = window.family else { return Err(refused()) };
    let next = user.window(parent.0).ok_or(state("次の親が無い"))?;
    if !window.role.guest_class() || !next.role.guest_class() || !window.children.is_empty() || family::holds_focus(user, child) {
        return Err(refused());
    }
    let visible = window.style & WS_VISIBLE != 0;
    let clear = |at: Hwnd| family::shown(user, at) && !child::clips_children(user, at) && !user.iconics.minimized(at);
    if visible && !(clear(old) && clear(parent)) {
        return Err(refused());
    }
    let before = child::spot(user, child)?;
    let [x, y, width, height] = before.place;
    let place = |message, rect, flags| {
        Step::Send(Send { hwnd: child, message, wparam: Param::Value(0), lparam: Param::Pos(WindowPos { hwnd: child, after: 0, rect, flags }), check: Check::Nothing })
    };
    let mut steps = if visible { child::conceal_steps(child, old, before) } else { Vec::new() };
    steps.extend([place(WM_WINDOWPOSCHANGING, [x, y, 0, 0], MOVING_FLAGS), Step::Send(Send::values(child, WM_CHILDACTIVATE, 0, 0))]);
    let mut after = before;
    if parent != old {
        let origin = family::origin(user, Family::Child { parent, id }).ok_or(state("次の親が無い"))?;
        after.rect = shifted(before.rect, origin.x.wrapping_add(x).wrapping_sub(before.rect.left), origin.y.wrapping_add(y).wrapping_sub(before.rect.top));
        steps.extend([Step::Effect(Effect::Reparent { hwnd: child, parent }), place(WM_WINDOWPOSCHANGED, [x, y, width, height], MOVED_FLAGS)]);
    }
    if visible {
        steps.extend(child::reveal_steps(child, parent, after, Drawing::Later));
    }
    seq::run(ctx, thread, steps, Done::Value(old.0))
}
