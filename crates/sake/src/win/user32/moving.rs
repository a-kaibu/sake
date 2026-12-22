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
//!   SWP_NOCLIENTMOVE を足す。既定の処理が、変わったものの WM_MOVE と WM_SIZE を送る)。ここまでは [`relocated`]。
//! - 親の無いウィンドウは、まだなら題名の欄を用意する ([`super::caption::ask_icons`])。
//! - 隠れたウィンドウの後の列の旗は、描き直しを求めても求めなくても同じ。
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
use super::input::WM_WINDOWPOSCHANGED;
use super::place::{HWND_TOP, MOVE_FLAGS, MOVED_HIDDEN, Relocation, SWP_NOMOVE, placed, positioning, relocation, sending, spanned};
use super::seq::{self, Check, Done, Effect, Param, Send, Step, WindowPos};
use super::{Family, Hwnd, Rect, Role, User, Window};

/// SWP_NOREDRAW。
const SWP_NOREDRAW: u32 = 0x0008;
/// CS_VREDRAW | CS_HREDRAW。
const CS_REDRAW: u32 = 0x0003;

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

/// WM_WINDOWPOSCHANGING の旗。
///
/// # 契約
/// - 後: 描き直しを求めれば [`MOVE_FLAGS`]、求めなければ SWP_NOREDRAW も @kani(user_move_flags) @test(sake::guests movequiet::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool) -> u32)]
const fn move_flags(repaint: bool) -> u32 {
    if repaint { MOVE_FLAGS } else { MOVE_FLAGS | SWP_NOREDRAW }
}

/// 見えるウィンドウの MoveWindow のうち測った形か: 左上を変えず大きさだけを変えて (`change`)、描き直しを求め (`repaint`)、クラスの様式
/// `class_style` に CS_HREDRAW・CS_VREDRAW の無い、`plain` (WS_CLIPCHILDREN でない親の、フォーカスも子も無い子) のもの。
///
/// # 契約
/// - 拒む: 上の形でなければ `MoveVisibleWindow` @kani(user_resize_shown_case)
/// - 後: 上の形 (guest/childseen.golden の view.shrink・view.grow) なら、WM_NCCALCSIZE と WM_WINDOWPOSCHANGED の旗
///
/// 篩型で絞らない: 旗と様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(Relocation, u32, bool, bool) -> Result<(u32, u32), User32Case>)]
pub(super) const fn resize_shown_case(change: Relocation, class_style: u32, repaint: bool, plain: bool) -> Result<(u32, u32), User32Case> {
    let Relocation::Sized { calc, placed } = change else { return Err(User32Case::MoveVisibleWindow) };
    if placed & SWP_NOMOVE != 0 && class_style & CS_REDRAW == 0 && repaint && plain { Ok((calc, placed)) } else { Err(User32Case::MoveVisibleWindow) }
}

/// 家族の位置 `family` のウィンドウが、メッセージの長方形の座標の元にする点 ([`super::family::origin`])。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 子は親のクライアントの左上、他は画面の左上 @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず、親の座標はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Family) -> Result<(i32, i32), End>)]
fn origin(user: &User, family: Family) -> Result<(i32, i32), End> {
    super::family::origin(user, family).map(|origin| (origin.x, origin.y)).ok_or(state("子の親が無い"))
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
/// - 後: 位置は [`told`] の座標、後ろの窓は `after`、旗は `flags` @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(&User, Hwnd, u32, u32) -> Result<WindowPos, End>)]
pub(super) fn standing(user: &User, hwnd: Hwnd, after: u32, flags: u32) -> Result<WindowPos, End> {
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    Ok(WindowPos { hwnd, after, rect: seq::position(told(user, window.family, window.window)?), flags })
}

/// ウィンドウ `hwnd` のクライアントが、前のクライアント `since` から変えていないものの SWP_* の旗。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 大きさが変わらなければ SWP_NOCLIENTSIZE、左上が変わらなければ SWP_NOCLIENTMOVE (guest/childmove.golden の position・size、setmenu.golden) @test(sake::guests childmove::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&User, Hwnd, Rect) -> Result<u32, End>)]
pub(super) fn unchanged(user: &User, hwnd: Hwnd, since: Rect) -> Result<u32, End> {
    let client = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client;
    let size = if since.size() == client.size() { seq::SWP_NOCLIENTSIZE } else { 0 };
    let corner = if (since.left, since.top) == (client.left, client.top) { seq::SWP_NOCLIENTMOVE } else { 0 };
    Ok(size | corner)
}

/// ウィンドウ `hwnd` を、大きさを変えずに [`super::User::placing`] の長方形へ動かす。
///
/// # 契約
/// - 拒む: 移す先かウィンドウが無いか、動かした座標が 32 ビットを超えれば内部の不変条件の違反
/// - 後: ウィンドウとクライアントと子孫が同じだけ動き、移す先を忘れる @test(sake::guests childmove::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 変えうる user — 移す先を取り出した後でウィンドウが無いと分かる
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<(), End>)]
pub(super) fn slide(user: &mut User, hwnd: Hwnd) -> Result<(), End> {
    let rect = user.placing.remove(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let window = user.window(hwnd.0).ok_or(state("移すウィンドウが無い"))?;
    let client = window.client.wrapped(rect.left.wrapping_sub(window.window.left), rect.top.wrapping_sub(window.window.top));
    user.place(hwnd, rect, client).ok_or(state("動かす先が 32 ビットを超えた"))
}

/// 関数 `api` の移す先 `given` (x、y、cx、cy) の、画面の座標の長方形。
///
/// # 契約
/// - 拒む: [`move_window_case`] の拒む形、[`super::child::placed`] の拒む子の位置と大きさなら `End`
/// - 後: 子は親のクライアントの左上から、他は画面の左上からの長方形 @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と大きさはどの値でも (足すだけ)
#[flux_rs::spec(fn(&User, &str, &Window, [i32; 4]) -> Result<Rect, End>)]
fn target(user: &User, api: &'static str, window: &Window, given: [i32; 4]) -> Result<Rect, End> {
    move_window_case(window.family, window.role != Role::Guest, window.style).map_err(|case| unsupported(api, case))?;
    match window.family {
        Family::Child { .. } => super::child::placed(origin(user, window.family)?, given.map(i32::cast_unsigned)).map_err(|case| unsupported(api, case)),
        Family::Top | Family::Owned { .. } => Ok(spanned(given)),
    }
}

/// # 契約
/// - 拒む: 無いウィンドウ、呼んだスレッドのウィンドウでないもの、見えるウィンドウの [`super::place::visible::move_visible`] と [`resize_shown`] の拒む形、[`stay_case`] と [`move_hidden`] の拒む形なら `End`
/// - 後: 負の幅と高さを 0 にする。見えるウィンドウは、子なら [`resize_shown`]、ポップアップなら [`super::place::visible::move_visible`]。見える重なるウィンドウと隠れたウィンドウは [`move_hidden`] の列を始めて TRUE @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn move_window(ctx: &mut Ctx<'_, '_, User>, (hwnd, x, y, cx, cy, repaint): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "MoveWindow";
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    if window.thread != ctx.thread() {
        return Err(unsupported(API, User32Case::OtherThreadsWindow));
    }
    let given = [x.cast_signed(), y.cast_signed(), cx.cast_signed().max(0), cy.cast_signed().max(0)];
    if !super::family::shown(ctx.dll(), handle) {
        return move_hidden(ctx, API, handle, given, repaint != 0);
    }
    match window.family {
        Family::Child { parent, .. } => resize_shown(ctx, API, handle, parent, given, repaint != 0),
        Family::Top | Family::Owned { .. } if window.style & super::frame::WS_POPUP != 0 => super::place::visible::move_visible(ctx, hwnd, given, repaint != 0),
        Family::Top | Family::Owned { .. } => {
            stay_case(window.menu.is_some(), ctx.dll().desktop.activation.active() == Some(handle)).map_err(|case| unsupported(API, case))?;
            move_hidden(ctx, API, handle, given, repaint != 0)
        }
    }
}

/// 見える重なるウィンドウを同じ長方形へ動かすと測った形か: メニューの行が無く (`menu` が偽)、活性 (`active` が真) のもの。
///
/// # 契約
/// - 拒む: メニューの行があれば `MoveVisibleOtherWindow`、活性でなければ `MoveVisibleInactive` @kani(user_stay_case)
/// - 後: 測った形 (guest/movequiet.golden の visible) なら `Ok(())`
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(bool, bool) -> Result<(), User32Case>)]
const fn stay_case(menu: bool, active: bool) -> Result<(), User32Case> {
    match (menu, active) {
        (true, _) => Err(User32Case::MoveVisibleOtherWindow),
        (false, false) => Err(User32Case::MoveVisibleInactive),
        (false, true) => Ok(()),
    }
}

/// 見えない親の中のものも含めて画面に出ていないウィンドウか、[`stay_case`] の通す見えるウィンドウ `handle` を `given` (左、上、幅、高さ) に置く (MoveWindow と、いつも描き直しを
/// 求める SetWindowPos([`MOVE_FLAGS`]) の `api`)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、[`target`] の拒む形なら `End`
/// - 後: 移す先の長方形を覚えて、[`shift_steps`] の列を始めて TRUE。最後のエラーは、変わった重なるウィンドウのアイコンを尋ねる段と、フォーカスのあるウィンドウを運び終えた所で 0 にする他は変えない (guest/childnest.golden の child.moved・grandchild.moved) @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests childmove::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, [i32; 4], bool) -> Result<Reply, End>)]
pub(super) fn move_hidden(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, given: [i32; 4], repaint: bool) -> Result<Reply, End> {
    let window = ctx.dll().window(handle.0).ok_or(unsupported(api, User32Case::MissingWindow))?;
    let target = target(ctx.dll(), api, window, given)?;
    ctx.dll_mut().placing.insert(handle, target);
    let thread = ctx.thread();
    seq::run(ctx, thread, shift_steps(handle, given, move_flags(repaint)).to_vec(), Done::Value(TRUE))
}

/// 覚えた移す先へ動かす段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING と、その後で [`relocated`] の列になる段 @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長方形と旗はどの値でも (写すだけ)
#[flux_rs::spec(fn(Hwnd, [i32; 4], u32) -> [Step; 2])]
pub(super) const fn shift_steps(hwnd: Hwnd, given: [i32; 4], flags: u32) -> [Step; 2] {
    [positioning(hwnd, HWND_TOP, given, flags), Step::Relocate(hwnd)]
}

/// WM_WINDOWPOSCHANGING の後の段 ([`Step::Relocate`] の中身): ウィンドウの今の長方形と、WM_GETMINMAXINFO の答えに収めた移す先との違いから決める。
///
/// # 契約
/// - 拒む: 画面に出ているウィンドウの長方形が変わるなら (測っていない) `End`、移す先を覚えていなければ内部の不変条件の違反
/// - 後: 変わらなければ (か、手続きがウィンドウを壊していれば) 移す先を忘れて空。位置だけなら運ぶ段、大きさが変われば WM_NCCALCSIZE、どちらも WM_WINDOWPOSCHANGED ([`relocation`] の旗) と、親の無いウィンドウなら題名の欄のアイコンを尋ねる段と、フォーカスのあるウィンドウなら最後のエラーを 0 にする段 (guest/childnest.golden の child.moved・grandchild.moved) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests childnest::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Hwnd) -> Result<Vec<Step>, End>)]
pub(super) fn relocated(user: &mut User, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let target = *user.placing.get(&hwnd).ok_or(state("移す先の長方形が無い"))?;
    let held = user.window(hwnd.0).map(|window| (window.window, super::family::listed(window.family)));
    let (now, listed) = held.unwrap_or((target, false));
    let change = relocation(MOVED_HIDDEN, (now.left, now.top) != (target.left, target.top), now.size() != target.size());
    if change != Relocation::Same && super::family::shown(&*user, hwnd) {
        return Err(unsupported("MoveWindow", User32Case::MoveVisibleOtherWindow));
    }
    let mut steps = match change {
        Relocation::Same => {
            user.placing.remove(&hwnd);
            return Ok(Vec::new());
        }
        Relocation::Moved { placed: flags } => vec![Step::Effect(Effect::Slide(hwnd)), placed(hwnd, flags)],
        Relocation::Sized { calc, placed: flags } => {
            vec![sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: calc }, Check::CalcSize(hwnd)), placed(hwnd, flags)]
        }
    };
    if listed {
        steps.push(Step::AskIcons(hwnd));
    }
    if super::family::holds_focus(user, hwnd) {
        steps.push(Step::Succeed);
    }
    Ok(steps)
}

/// 見える親 `parent` の中の見える子 `handle` の大きさを変える (MoveWindow の `api`)。
///
/// # 契約
/// - 拒む: [`target`] の拒む形、[`resize_shown_case`] の拒む形なら `End`。無い子は内部の不変条件の違反
/// - 後: 移す先の長方形を覚えて、WM_NCCALCSIZE の後に描き直しを入れる、このモジュールの初めに書いた列を始めて TRUE @test(sake::guests childseen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 移す先を覚えた後で列を始める途中で止まる
/// - 順序: 移す先を覚えてから列を始める
///
/// 篩型で絞らない: 番地や長方形はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Hwnd, [i32; 4], bool) -> Result<Reply, End>)]
fn resize_shown(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, parent: Hwnd, given: [i32; 4], repaint: bool) -> Result<Reply, End> {
    let window = ctx.dll().window(handle.0).ok_or(state("大きさを変える子が無い"))?;
    let target = target(ctx.dll(), api, window, given)?;
    let (old, client) = (window.window, window.client);
    let change = relocation(MOVE_FLAGS, (old.left, old.top) != (target.left, target.top), old.size() != target.size());
    let class_style = ctx.dll().local.classes.get(&window.atom).map_or(0, |class| class.style);
    let plain = window.children.is_empty() && !super::family::holds_focus(ctx.dll(), handle) && !super::child::clips_children(ctx.dll(), parent);
    let (calc, flags) = resize_shown_case(change, class_style, repaint, plain).map_err(|case| unsupported(api, case))?;
    ctx.dll_mut().placing.insert(handle, target);
    let send = |message, wparam, lparam, check| Step::Send(Send { hwnd: handle, message, wparam, lparam, check });
    let steps = vec![
        positioning(handle, HWND_TOP, given, MOVE_FLAGS),
        send(WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd: handle, after: HWND_TOP, flags: calc }, Check::CalcSize(handle)),
        Step::Effect(Effect::Resized { hwnd: handle, old }),
        super::child::erase(parent),
        send(WM_WINDOWPOSCHANGED, Param::Value(0), Param::Reshaped { hwnd: handle, after: HWND_TOP, flags, since: client }, Check::Nothing),
        Step::Effect(Effect::Present(handle)),
    ];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

#[cfg(kani)]
mod proofs;
