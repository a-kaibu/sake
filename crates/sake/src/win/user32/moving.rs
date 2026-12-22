//! ウィンドウの長方形を替える所: MoveWindow と、替えた長方形を子孫へ伝える規則。
//!
//! Windows 実機 (808) で測った、隠れたウィンドウへの MoveWindow (題名の欄のある重なるウィンドウは guest/movewin.golden・
//! topmove.golden、見えない親の中のゲストのクラスの子は guest/childmove.golden・dlgchild.golden):
//!
//! - WM_WINDOWPOSCHANGING (渡した位置と大きさ、SWP_NOZORDER | SWP_NOACTIVATE、描き直しを求めなければ SWP_NOREDRAW も。重なる
//!   ウィンドウなら既定の処理が WM_GETMINMAXINFO を送る)。長方形が今と同じなら、それで終える。
//! - 大きさが変われば WM_NCCALCSIZE (wParam 1。WINDOWPOS の旗は次の WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と
//!   SWP_NOCLIENTMOVE を足したもの)。位置だけが変わるなら送らずに、クライアントも同じだけ動かす。
//! - WM_WINDOWPOSCHANGED (隠れているので SWP_NOREDRAW、変わらないものの SWP_NOSIZE・SWP_NOMOVE・SWP_NOCLIENTSIZE・
//!   SWP_NOCLIENTMOVE を足す。既定の処理が、変わったものの WM_MOVE と WM_SIZE を送る)。
//! - 親の無いウィンドウは、まだなら題名の欄を用意する ([`super::caption::ask_icons`])。
//!
//! 見える親の中の見える子の大きさを変えるとき (guest/childseen.golden) は、WM_NCCALCSIZE の後に描き直し ([`super::exposure`]) を入れ、
//! WM_WINDOWPOSCHANGED の旗に SWP_NOREDRAW を立てない。
//!
//! 子の WINDOWPOS と NCCALCSIZE_PARAMS の長方形は、親のクライアントの左上からの座標である。子孫は、親のクライアントの左上が動いた
//! だけ、何も受け取らずに動く。

use crate::end::End;
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::{Reply, state};
use super::api::WM_NCCALCSIZE;
use super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Rect, Role, User, Window};

/// SWP_NOSIZE・SWP_NOMOVE・SWP_NOREDRAW。
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOREDRAW: u32 = 0x0008;
/// CS_VREDRAW | CS_HREDRAW。
const CS_REDRAW: u32 = 0x0003;
/// MoveWindow の旗 (SWP_NOZORDER | SWP_NOACTIVATE)。
const MOVE_FLAGS: u32 = 0x0014;
/// HWND_TOP。
const HWND_TOP: u32 = 0;

/// MoveWindow で動かせると測ったウィンドウか: 親の無いウィンドウのうち題名の欄のある重なるものか
/// 大きさを変える枠の無いポップアップ (guest/oncecapmove.golden) か、`control` でない子。
///
/// # 契約
/// - 拒む: コントロールか、題名の欄の無い重なるウィンドウか大きさを変える枠のあるポップアップなら、その場合 @kani(user_move_window_case)
/// - 後: 測った形なら `Ok(())`
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(Family, bool, u32) -> Result<(), User32Case>)]
pub(super) const fn move_window_case(family: Family, control: bool, style: u32) -> Result<(), User32Case> {
    let framed = if style & super::frame::WS_POPUP == 0 { super::frame::captioned(style) } else { style & super::frame::WS_THICKFRAME == 0 };
    let measured = match family {
        Family::Child { .. } => !control,
        Family::Top | Family::Owned { .. } => framed,
    };
    if measured { Ok(()) } else { Err(User32Case::MoveOtherStyle) }
}

/// 見えるウィンドウの MoveWindow のうち測った形か: 左上を変えず大きさだけを変えて (`kept`)、描き直しを求め (`repaint`)、クラスの様式
/// `class_style` に CS_HREDRAW・CS_VREDRAW の無い、`plain` (WS_CLIPCHILDREN でない親の、フォーカスも子も無い子) のもの。
///
/// # 契約
/// - 拒む: 上の形でなければ `MoveVisibleWindow` @kani(user_resize_shown_case)
/// - 後: 上の形 (guest/childseen.golden の view.shrink・view.grow) なら `Ok(())`
///
/// 篩型で絞らない: 旗と様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool, bool) -> Result<(), User32Case>)]
pub(super) const fn resize_shown_case(kept: u32, class_style: u32, repaint: bool, plain: bool) -> Result<(), User32Case> {
    if kept == SWP_NOMOVE && class_style & CS_REDRAW == 0 && repaint && plain { Ok(()) } else { Err(User32Case::MoveVisibleWindow) }
}

/// 長方形 `old` を `new` に替えるとき、変わらないものの旗。
///
/// # 契約
/// - 後: 大きさが同じなら SWP_NOSIZE、左上が同じなら SWP_NOMOVE @test(sake::guests childmove::the_default_host_matches_windows) @kani(user_move_kept)
///
/// 篩型で絞らない: 座標はどの値でも (32 ビットで回して引き、比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Rect, Rect) -> u32)]
pub(super) const fn kept(old: Rect, new: Rect) -> u32 {
    let size = old.right.wrapping_sub(old.left) == new.right.wrapping_sub(new.left) && old.bottom.wrapping_sub(old.top) == new.bottom.wrapping_sub(new.top);
    let corner = old.left == new.left && old.top == new.top;
    (if size { SWP_NOSIZE } else { 0 }) | (if corner { SWP_NOMOVE } else { 0 })
}

/// 家族の位置 `family` のウィンドウが、メッセージの長方形の座標の元にする点 (画面の座標)。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上、他は画面の左上 @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず、親の座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Family) -> Result<(i32, i32), End>)]
fn origin(user: &User, family: Family) -> Result<(i32, i32), End> {
    match family {
        Family::Child { parent, .. } => user.window(parent.0).map(|parent| (parent.client.left, parent.client.top)).ok_or(state("子の親が無い")),
        Family::Top | Family::Owned { .. } => Ok((0, 0)),
    }
}

/// 画面の座標の長方形 `rect` を、`family` のウィンドウがメッセージで受け取る座標にする。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上からの長方形、他は画面の座標のまま @test(sake::guests childmove::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Family, Rect) -> Result<Rect, End>)]
pub(super) fn told(user: &User, family: Family, rect: Rect) -> Result<Rect, End> {
    let (x, y) = origin(user, family)?;
    Ok(rect.wrapped(x.wrapping_neg(), y.wrapping_neg()))
}

/// [`told`] の逆: `family` のウィンドウがメッセージで答えた長方形を、画面の座標にする。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上を足した長方形、他はそのまま @test(sake::guests childmove::the_default_host_matches_windows)
#[flux_rs::spec(fn(&User, Family, Rect) -> Result<Rect, End>)]
pub(super) fn heard(user: &User, family: Family, rect: Rect) -> Result<Rect, End> {
    let (x, y) = origin(user, family)?;
    Ok(rect.wrapped(x, y))
}

/// ウィンドウ `hwnd` の今の位置と大きさの WINDOWPOS。
///
/// # 契約
/// - 拒む: ウィンドウか、子の親が無ければ内部の不変条件の違反
/// - 後: 位置は [`told`] の座標、後ろの窓は `after`、旗は `flags`。前のクライアント `since` があれば、そこから大きさが変わらなければ SWP_NOCLIENTSIZE、左上が変わらなければ SWP_NOCLIENTMOVE を足す (guest/childmove.golden の position・size、setmenu.golden) @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, u32, Option<Rect>) -> Result<WindowPos, End>)]
pub(super) fn standing(user: &User, hwnd: Hwnd, after: u32, flags: u32, since: Option<Rect>) -> Result<WindowPos, End> {
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    let client = window.client;
    let still = since.map_or(0, |old| {
        let size = if old.size() == client.size() { seq::SWP_NOCLIENTSIZE } else { 0 };
        let corner = if (old.left, old.top) == (client.left, client.top) { seq::SWP_NOCLIENTMOVE } else { 0 };
        size | corner
    });
    let flags = flags | still;
    Ok(WindowPos { hwnd, after, rect: seq::position(told(user, window.family, window.window)?), flags })
}

/// ウィンドウ `hwnd` の長方形を `rect` に、クライアントの長方形を `client` に替え、子孫を、クライアントの左上が動いただけ動かす。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 子孫の長方形は、親のクライアントの左上からの位置と大きさを変えない (guest/topmove.golden) @test(sake::guests topmove::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut User, Hwnd, Rect, Rect) -> Result<(), End>)]
pub(super) fn relocate(user: &mut User, hwnd: Hwnd, rect: Rect, client: Rect) -> Result<(), End> {
    let window = user.windows.get_mut(&hwnd).ok_or(state("移すウィンドウが無い"))?;
    let (dx, dy) = (client.left.wrapping_sub(window.client.left), client.top.wrapping_sub(window.client.top));
    window.window = rect;
    window.client = client;
    if (dx, dy) != (0, 0) {
        for inner in super::family::descendants(user, hwnd) {
            if let Some(window) = user.windows.get_mut(&inner) {
                window.window = window.window.wrapped(dx, dy);
                window.client = window.client.wrapped(dx, dy);
            }
        }
    }
    Ok(())
}

/// ウィンドウ `hwnd` を、大きさを変えずに [`super::User::placing`] の長方形へ動かす。
///
/// # 契約
/// - 拒む: 移す先かウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウとクライアントと子孫が同じだけ動き、移す先を忘れる @test(sake::guests childmove::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 移す先を取り出した後でウィンドウが無いと分かる
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn slide(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let rect = user.placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let window = user.window(hwnd.0).ok_or(state("移すウィンドウが無い"))?;
    let client = window.client.wrapped(rect.left.wrapping_sub(window.window.left), rect.top.wrapping_sub(window.window.top));
    relocate(user, hwnd, rect, client)
}

/// MoveWindow の移す先 `given` (x、y、cx、cy) の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: [`move_window_case`] の拒む形、[`super::child::placed`] の拒む子の位置と大きさ、WM_GETMINMAXINFO の既定の範囲が大きさを変える重なるウィンドウなら `End`
/// - 後: 子は親のクライアントの左上から、他は画面の左上からの長方形 @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (足すだけ)
#[flux_rs::spec(fn(&User, &Window, [u32; 4]) -> Result<Rect, End>)]
fn target(user: &User, window: &Window, given: [u32; 4]) -> Result<Rect, End> {
    const API: &str = "MoveWindow";
    move_window_case(window.family, window.role != Role::Guest, window.style).map_err(|case| unsupported(API, case))?;
    match window.family {
        Family::Child { .. } => super::child::placed(origin(user, window.family)?, given).map_err(|case| unsupported(API, case)),
        Family::Top | Family::Owned { .. } => {
            let [left, top, width, height] = given.map(u32::cast_signed);
            let target = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
            let limits = super::frame::min_max(super::frame::window_insets(API, window)?);
            if super::frame::track(target, &limits) != Some(target) {
                return Err(unsupported(API, User32Case::MoveTracked));
            }
            Ok(target)
        }
    }
}

/// # 契約
/// - 拒む: 呼んだスレッドのウィンドウでないか、[`target`] の拒む形か、見えるウィンドウで [`resize_shown_case`] の拒む形なら `End`
/// - 後: 移す先の長方形を覚えて、このモジュールの初めに書いた列を始めて TRUE。最後のエラーは、重なるウィンドウのアイコンを尋ねる段と、フォーカスのあるウィンドウを運び終えた所で 0 にする他は変えない (guest/childnest.golden の child.moved・inner.smaller・deep.moved) @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests topmove::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let thread = ctx.thread();
    const API: &str = "MoveWindow";
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != thread {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let given = [x, y, cx, cy];
    let target = target(ctx.dll(), window, given)?;
    let (kept, old, client) = (kept(window.window, target), window.window, window.client);
    let shown_parent = match window.family {
        Family::Child { parent, .. } if super::family::shown(ctx.dll(), handle) => {
            let class_style = ctx.dll().local.classes.get(&window.atom).map_or(0, |class| class.style);
            let plain = window.children.is_empty() && !super::family::holds_focus(ctx.dll(), handle) && !super::child::clips_children(ctx.dll(), parent);
            resize_shown_case(kept, class_style, repaint != 0, plain).map_err(|case| unsupported(API, case))?;
            Some(parent)
        }
        Family::Child { .. } => None,
        Family::Top | Family::Owned { .. } if window.visible => return Err(unsupported(API, User32Case::MoveVisibleWindow)),
        Family::Top | Family::Owned { .. } => None,
    };
    let listed = super::family::listed(window.family);
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let asked = if repaint == 0 { MOVE_FLAGS | SWP_NOREDRAW } else { MOVE_FLAGS };
    let mut steps = vec![send(WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd: handle, after: HWND_TOP, rect: given.map(u32::cast_signed), flags: asked }), Check::Nothing)];
    if kept == SWP_NOSIZE | SWP_NOMOVE {
        steps.push(Step::Effect(Effect::Unplace(handle)));
        return seq::run(ctx, thread, steps, Done::Value(TRUE));
    }
    let flags = MOVE_FLAGS | kept | if shown_parent.is_some() { 0 } else { SWP_NOREDRAW };
    if kept & SWP_NOSIZE == 0 {
        let calc = flags | seq::SWP_NOCLIENTSIZE | seq::SWP_NOCLIENTMOVE;
        steps.push(send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: calc }, Check::CalcSize(handle)));
    } else {
        steps.push(Step::Effect(Effect::Slide(handle)));
    }
    if let Some(parent) = shown_parent {
        steps.extend([Step::Effect(Effect::Resized { hwnd: handle, old }), super::exposure::erase_step(parent)]);
    }
    steps.push(send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Placed { hwnd: handle, after: HWND_TOP, flags, since: Some(client) }, Check::Nothing));
    if shown_parent.is_some() {
        steps.push(Step::Effect(Effect::Present(ctx.dll().root_of(handle))));
    }
    if listed {
        steps.extend(super::caption::ask_icons(ctx.dll_mut(), handle));
    }
    if super::family::holds_focus(ctx.dll(), handle) {
        steps.push(Step::Succeed);
    }
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

#[cfg(kani)]
mod proofs;
