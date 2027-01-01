//! ウィンドウの長方形を替える所: MoveWindow と、替えた長方形を子孫へ伝える規則。
//!
//! Windows 実機 (808) で測った、隠れたウィンドウへの MoveWindow (題名の欄のある重なるウィンドウは guest/movewin.golden・
//! topmove.golden・movequiet.golden (CI の Windows)、見えない親の中のゲストのクラスの子は guest/childmove.golden・dlgchild.golden):
//!
//! - 負の幅と高さは 0 にしてから始める。
//! - WM_WINDOWPOSCHANGING (渡した位置と大きさ、SWP_NOZORDER | SWP_NOACTIVATE、描き直しを求めなければ SWP_NOREDRAW も。重なる
//!   ウィンドウなら既定の処理が WM_GETMINMAXINFO を送る)。その答えの範囲 ([`super::frame::tracked`]) に収めた長方形が、その時の長方形と同じなら、
//!   それで終える。
//! - 大きさが変われば WM_NCCALCSIZE (wParam 1。WINDOWPOS の旗は次の WM_WINDOWPOSCHANGED の旗に SWP_NOCLIENTSIZE と
//!   SWP_NOCLIENTMOVE を足したもの)。位置だけが変わるなら送らずに、クライアントも同じだけ動かす。
//! - WM_WINDOWPOSCHANGED (隠れているので SWP_NOREDRAW、変わらないものの SWP_NOSIZE・SWP_NOMOVE・SWP_NOCLIENTSIZE・
//!   SWP_NOCLIENTMOVE を足す。既定の処理が、変わったものの WM_MOVE と WM_SIZE を送る)。ここまでは [`super::place::asked::requested`]。
//! - 親の無いウィンドウは、まだなら題名の欄を用意する ([`super::caption::ask_icons`])。
//! - 隠れたウィンドウの後の列の旗は、描き直しを求めても求めなくても同じ。
//! - 大きさを変えない SetWindowPos ([`SLIDE_FLAGS`]。Unity 5.6 が作った直後に呼ぶ) も、渡した幅と高さを写して同じ列を送る (guest/unitywin.golden)。
//!
//! 見える親の中の見える子の大きさを変えるとき (guest/childseen.golden) は、WM_NCCALCSIZE の後に描き直し ([`super::exposure`]) を入れ、
//! WM_WINDOWPOSCHANGED の旗に SWP_NOREDRAW を立てない。
//!
//! 子の WINDOWPOS と NCCALCSIZE_PARAMS の長方形は、親のクライアントの左上からの座標である。子孫は、親のクライアントの左上が動いた
//! だけ、何も受け取らずに動く。

#[cfg(kani)]
mod proofs;

use sake_geom::Point;
use sake_gdi32::windowed::WindowSurfaces;
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Bool32, Coord, Extent};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use super::place::{MOVE_FLAGS, SWP_NOREDRAW, SWP_NOSIZE, asking, spanned};
use super::seq::{self, Done, Step, WindowPos};
use super::{Family, Hwnd, Rect, User, Window};

/// 描き直さずに位置だけを変える SetWindowPos の旗 ([`MOVE_FLAGS`] に SWP_NOSIZE と SWP_NOREDRAW)。
pub(super) const SLIDE_FLAGS: u32 = MOVE_FLAGS | SWP_NOSIZE | SWP_NOREDRAW;
/// CS_VREDRAW | CS_HREDRAW。
const CS_REDRAW: u32 = 0x0003;

/// MoveWindow で動かせると測ったウィンドウか: 親の無いウィンドウのうち題名の欄のある重なるものか
/// 大きさを変える枠の無いポップアップ (guest/oncecapmove.golden) か、`control` でない子。
///
/// # 契約
/// - 拒む: コントロールか、題名の欄の無い重なるウィンドウか大きさを変える枠のあるポップアップなら、その場合 @kani(user_move_window_case)
/// - 後: 測った形なら `Ok(())`
pub(super) const fn move_window_case(family: Family, control: bool, style: u32) -> Result<(), User32Case> {
    let framed = if style & super::frame::WS_POPUP == 0 { super::frame::captioned(style) } else { style & super::frame::WS_THICKFRAME == 0 };
    let measured = match family {
        Family::Child { .. } => !control,
        Family::Top | Family::Owned { .. } => framed,
    };
    if measured { Ok(()) } else { Err(User32Case::MoveOtherStyle) }
}

/// WM_WINDOWPOSCHANGING の旗。
///
/// # 契約
/// - 後: 描き直しを求めれば [`MOVE_FLAGS`]、求めなければ SWP_NOREDRAW も @kani(user_move_flags) @test(sake::guests movequiet::the_default_host_matches_windows)
const fn move_flags(repaint: bool) -> u32 {
    if repaint { MOVE_FLAGS } else { MOVE_FLAGS | SWP_NOREDRAW }
}

/// 家族の位置 `family` のウィンドウが、メッセージの長方形の座標の元にする点 ([`super::family::origin`])。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上、他は画面の左上 @test(sake::guests childmove::the_default_host_matches_windows)
fn origin(user: &User, family: Family) -> Result<(i32, i32), End> {
    super::family::origin(user, family).map(|origin| (origin.x, origin.y)).ok_or(state("子の親が無い"))
}

/// 画面の座標の長方形 `rect` を、`family` のウィンドウがメッセージで受け取る座標にする。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上からの長方形、他は画面の座標のまま @test(sake::guests childmove::the_default_host_matches_windows)
pub(super) fn told(user: &User, family: Family, rect: Rect) -> Result<Rect, End> {
    let (x, y) = origin(user, family)?;
    Ok(rect.wrapped(sake_user32_core::extents::negated(Point { x, y })))
}

/// [`told`] の逆: `family` のウィンドウがメッセージで答えた長方形を、画面の座標にする。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上を足した長方形、他はそのまま @test(sake::guests childmove::the_default_host_matches_windows)
pub(super) fn heard(user: &User, family: Family, rect: Rect) -> Result<Rect, End> {
    let (x, y) = origin(user, family)?;
    Ok(rect.wrapped(Point { x, y }))
}

/// ウィンドウ `hwnd` の今の位置と大きさの WINDOWPOS。
///
/// # 契約
/// - 拒む: ウィンドウか、子の親が無ければ内部の不変条件の違反
/// - 後: 位置は [`told`] の座標、後ろの窓は `after`、旗は `flags` @test(sake::guests childmove::the_default_host_matches_windows)
pub(super) fn standing(user: &User, hwnd: Hwnd, after: u32, flags: u32) -> Result<WindowPos, End> {
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    Ok(WindowPos { hwnd, after, rect: seq::position(told(user, window.family, window.window)?), flags })
}

/// ウィンドウ `hwnd` のクライアントが、前のクライアント `since` から変えていないものの SWP_* の旗。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 大きさが変わらなければ SWP_NOCLIENTSIZE、左上が変わらなければ SWP_NOCLIENTMOVE (guest/childmove.golden の position・size、setmenu.golden) @test(sake::guests childmove::the_default_host_matches_windows)
pub(super) fn unchanged(user: &User, hwnd: Hwnd, since: Rect) -> Result<u32, End> {
    let client = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client();
    let size = if since.size() == client.size() { seq::SWP_NOCLIENTSIZE } else { 0 };
    let corner = if (since.left, since.top) == (client.left, client.top) { seq::SWP_NOCLIENTMOVE } else { 0 };
    Ok(size | corner)
}

/// ウィンドウ `hwnd` を、大きさを変えずに [`super::User::placing`] の長方形へ動かす。
///
/// # 契約
/// - 拒む: 移す先かウィンドウが無いか、動かした座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: ウィンドウとクライアントと子孫が同じだけ動き、移す先を忘れる @test(sake::guests childmove::the_default_host_matches_windows)
/// - 失敗: 変えうる user — 移す先を取り出した後でウィンドウが無いと分かる
#[flux_rs::spec(fn(&mut User, &mut WindowSurfaces, Hwnd) -> Result<(), End>)]
pub(super) fn slide(user: &mut User, surfaces: &mut WindowSurfaces, hwnd: Hwnd) -> Result<(), End> {
    let rect = user.placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let window = user.window(hwnd.0).ok_or(state("移すウィンドウが無い"))?;
    let client = window.client().wrapped(sake_user32_core::shapes::Move { from: Point { x: window.window.left, y: window.window.top }, to: Point { x: rect.left, y: rect.top } }.offset());
    user.windows.place(surfaces, hwnd, rect, client).ok_or(state("動かす先が 32 ビットを超えた"))
}

/// 関数 `api` の移す先 `given` (x、y、cx、cy) の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: [`move_window_case`] の拒む形、[`super::child::placed`] の拒む子の位置と大きさなら `End`
/// - 後: 子は親のクライアントの左上から、他は画面の左上からの長方形。見えない親の中のコントロールは子と同じに受ける @test(sake::guests sheetpage::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
fn target(user: &User, api: &'static str, (handle, window): (Hwnd, &Window), given: [i32; 4]) -> Result<Rect, End> {
    // 見えない親の中のコントロール (プロパティシートの下のボタンとタブ) は、ゲストの子と同じに置く。
    let unseen = matches!(window.family, Family::Child { parent, .. } if !user.windows.shown(parent));
    // 押しボタンは大きさを変えずに動かす形だけを測った (guest/movebutton.golden)。
    let moved_button = user.roles.of(handle).push_button() && window.window.size() == spanned(given).size();
    move_window_case(window.family, !user.roles.of(handle).guest_class() && !moved_button && !unseen, window.style).map_err(|case| unsupported(api, case))?;
    match window.family {
        Family::Child { .. } => super::child::placed(origin(user, window.family)?, given.map(i32::cast_unsigned)).map_err(|case| unsupported(api, case)),
        Family::Top | Family::Owned { .. } => Ok(spanned(given)),
    }
}

/// # 契約
/// - 拒む: 無いウィンドウ、呼んだスレッドのウィンドウでないもの、見えるウィンドウの [`super::place::visible::move_visible`] と [`move_child`] の拒む形、[`stay_case`] と [`move_hidden`] の拒む形なら `End`
/// - 後: 負の幅と高さを 0 にする。見えるウィンドウは、子なら [`move_child`]、ポップアップなら [`super::place::visible::move_visible`]。見える重なるウィンドウと隠れたウィンドウは [`move_hidden`] の列を始めて TRUE @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Coord, Coord, Extent, Extent, Bool32)) -> Result<Reply, End>)]
pub(super) fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (Hwnd, Coord, Coord, Extent, Extent, Bool32)) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let handle = hwnd;
    if let Err(reply) = super::api::own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    let window = ctx.dll().window(hwnd.0).ok_or(state("動かすウィンドウが無い"))?;
    ctx.dll().refuse_minimized(API, hwnd)?;
    let given = [x.0, y.0, cx.0.max(0), cy.0.max(0)];
    if !ctx.dll().windows.shown(handle) {
        return move_hidden(ctx, API, handle, given, move_flags(repaint.0 != 0), None);
    }
    match window.family {
        Family::Child { .. } => move_child(ctx, API, handle, given, repaint.0 != 0),
        Family::Top | Family::Owned { .. } if window.style & super::frame::WS_POPUP != 0 => super::place::visible::move_visible(ctx, hwnd.0, given, repaint.0 != 0),
        // 長方形の変わる重なるウィンドウは、SetWindowPos と同じ列 (guest/topsize.golden)。
        Family::Top | Family::Owned { .. } if repaint.0 != 0 && window.window != spanned(given) => super::reshape::reshape(ctx, hwnd.0, given, MOVE_FLAGS, true),
        Family::Top | Family::Owned { .. } => {
            stay_case(ctx.dll().bars.has(handle), ctx.dll().desktop.activation.active() == Some(handle)).map_err(|case| unsupported(API, case))?;
            move_hidden(ctx, API, handle, given, move_flags(repaint.0 != 0), None)
        }
    }
}

/// 見える重なるウィンドウを同じ長方形へ動かすと測った形か: メニューの行が無く (`menu` が偽)、活性 (`active` が真) のもの。
///
/// # 契約
/// - 拒む: メニューの行があれば `MoveVisibleOtherWindow`、活性でなければ `MoveVisibleInactive` @kani(user_stay_case)
/// - 後: 測った形 (guest/movequiet.golden の visible) なら `Ok(())`
const fn stay_case(menu: bool, active: bool) -> Result<(), User32Case> {
    match (menu, active) {
        (true, _) => Err(User32Case::MoveVisibleOtherWindow),
        (false, false) => Err(User32Case::MoveVisibleInactive),
        (false, true) => Ok(()),
    }
}

/// 見えない親の中のものも含めて画面に出ていないウィンドウか、[`stay_case`] の通す見えるウィンドウ `handle` を `given` (左、上、幅、高さ) に置く (MoveWindow と、[`MOVE_FLAGS`] か
/// [`SLIDE_FLAGS`] の SetWindowPos の `api`。`flags` は渡した旗で、SWP_NOSIZE なら幅と高さは今のまま)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`target`] の拒む形なら `End`
/// - 後: 移す先の長方形を覚えて、[`asking`] の列を始めて TRUE。最後のエラーは、変わった重なるウィンドウのアイコンを尋ねる段と、フォーカスのあるウィンドウを運び終えた所で 0 にする他は変えない (guest/childnest.golden の child.moved・grandchild.moved) @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests unitywin::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [i32; 4], u32, Option<Step>) -> Result<Reply, End>)]
pub(super) fn move_hidden(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, given: [i32; 4], flags: u32, then: Option<Step>) -> Result<Reply, End> {
    let window = ctx.dll().window(handle.0).ok_or(unsupported(api, User32Case::MissingWindow))?;
    let target = target(ctx.dll(), api, (handle, window), given)?;
    ctx.dll_mut().placing.insert(handle, target);
    let thread = ctx.thread();
    seq::run(ctx, thread, std::iter::once(asking(handle, given, flags)).chain(then).collect(), Done::Value(TRUE))
}

/// 見える親 `parent` の中の見える子 `handle` を `given` に置く (MoveWindow の `api`)。見えるまま置く列は
/// [`super::child::shift::shown::steps`] で、SetWindowPos と同じ。
///
/// # 契約
/// - 拒む: 描き直しを求めない移し方と、縁があって CS_HREDRAW・CS_VREDRAW のクラスの子の大きさ替えは `MoveVisibleWindow`。[`move_hidden`] の拒む形なら `End`。無い子は内部の不変条件の違反
/// - 後: [`move_hidden`] の列を始めて TRUE @test(sake::guests resizeclass::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows) @test(sake::guests minimize::the_default_host_matches_windows) @test(sake::guests movetree::the_default_host_matches_windows) @test(sake::guests movefocus::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [i32; 4], bool) -> Result<Reply, End>)]
fn move_child(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, given: [i32; 4], repaint: bool) -> Result<Reply, End> {
    let user = ctx.dll();
    let window = user.window(handle.0).ok_or(state("動かす子が無い"))?;
    // 縁のある子の大きさ替えで残る画素はクライアントの分だけで、全体を描き直さない側の形はこの列が持たない。
    let bordered = window.window != window.client() && window.window.size() != spanned(given).size();
    let redraws = user.local.classes.get(&window.atom).is_some_and(|class| class.style & CS_REDRAW != 0);
    if !repaint || bordered && redraws {
        return Err(unsupported(api, User32Case::MoveVisibleWindow));
    }
    move_hidden(ctx, api, handle, given, MOVE_FLAGS, None)
}
