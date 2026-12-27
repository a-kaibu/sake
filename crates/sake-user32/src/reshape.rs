//! 見えて前面の題名の欄のあるウィンドウを SetWindowPos (SWP_NOZORDER | SWP_NOACTIVATE と、それに SWP_NOMOVE を足したもの) で動かし、
//! 大きさを変える。体験版 b502 (QLIE) は、見せたフォームをこれで広げて置く。
//!
//! Windows 実機 (guest/formmove.golden・guest/qlieform.golden) の決まり:
//! - WM_WINDOWPOSCHANGING (渡した値) を送り、長方形が変わらなければそれで終えて最後のエラーを変えない。
//! - 大きさが変われば WM_NCCALCSIZE (wParam 1)・WM_NCPAINT (領域)・WM_ERASEBKGND・WM_WINDOWPOSCHANGED。クライアントは左上をそろえて
//!   運ばれ、描いてある所 (前と後のクライアントの重なりから、描き直しを待つ領域を除いたもの) は描き直さない。広がった所と、
//!   待っていた領域が新しい更新の領域。WM_NCPAINT の領域は前と後のウィンドウの和から描いてある所を除いたもの (画面の座標)。
//! - 位置だけが変われば WM_NCCALCSIZE を送らない。描き直しを待つ領域があるときだけ、WM_NCPAINT (前のウィンドウから後のウィンドウを
//!   除いた所と、待つ領域) と WM_ERASEBKGND を送る。
//! - WM_ERASEBKGND は更新の領域が空でも送り、その DC は更新の領域だけに描ける。
//! - WINDOWPOS の旗は隠れたウィンドウの列 ([`super::place::relocation`]) から SWP_NOREDRAW を除いたもの。変わったら最後のエラーは 0。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_geom::{Point, Size};
use sake::end::End;
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake_gdi32::regions::{Mode, combine_scanline};
use sake_gdi32::surface::{Area, Region};
use sake::win::{Reply, state};

use super::defproc::WM_ERASEBKGND;
use super::grow::area;
use super::place::{HWND_TOP, MOVE_FLAGS, Relocation, SWP_NOMOVE, SWP_NOSIZE, WM_NCCALCSIZE, WM_NCPAINT, placed, positioning, relocation};
use super::input::WM_WINDOWPOSCHANGED;
use super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::{Hwnd, Rect, User, Window};

/// SWP_NOMOVE を足した [`MOVE_FLAGS`] (大きさだけを変える)。
pub(super) const SIZE_FLAGS: u32 = MOVE_FLAGS | SWP_NOMOVE;
/// 位置も大きさも変えない [`SIZE_FLAGS`] (SWP_NOSIZE を足す)。
pub(super) const STAY_FLAGS: u32 = SIZE_FLAGS | SWP_NOSIZE;

/// 動かした後の、枠の描き直しの領域 (画面の座標) と更新の領域 (クライアントの座標)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Exposed {
    /// WM_NCPAINT の領域。
    pub frame: Region,
    /// 更新の領域。
    pub update: Region,
}

/// 左上を原点にした、`rect` と同じ大きさの矩形。
///
/// # 契約
/// - 後: 左上が原点の、幅と高さの同じ矩形 @test(sake::guests formmove::the_default_host_matches_windows)
fn extent(rect: Rect) -> Area {
    let (width, height) = rect.size();
    Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) })
}

/// 前のウィンドウとクライアント (`old`) から後のもの (`new`) へ大きさを変えたときに描き直す所 (`update` は描き直しを待つ領域)。
///
/// # 契約
/// - 後: 描いてある所は前と後のクライアントの (左上をそろえた) 重なりから `update` を除いたもの。更新の領域は新しいクライアントの残り、枠の領域は前と後のウィンドウと (クライアントと共に動いた) `update` の和の残り @test(resizing_repaints_all_but_the_drawn_client) @test(sake::guests formmove::the_default_host_matches_windows)
pub(super) fn resized(old: [Rect; 2], new: [Rect; 2], update: &Region) -> Exposed {
    let [old_window, old_client] = old;
    let [new_window, new_client] = new;
    let whole = extent(new_client);
    let kept = combine_scanline(&[extent(old_client).intersect(whole)], update.areas(), Mode::Diff);
    let windows = combine_scanline(&[area(old_window)], &[area(new_window)], Mode::Or);
    let drawn = kept.offset(Point { x: i64::from(new_client.left), y: i64::from(new_client.top) });
    // 描き直しを待つ領域はクライアントと共に動き、縮んだクライアントやウィンドウの外に残っても枠と共に描かせる (Windows 実機 guest/formstay.golden の pending.menu)。
    let pending = update.offset(Point { x: i64::from(new_client.left), y: i64::from(new_client.top) });
    let whole_frame = combine_scanline(windows.areas(), pending.areas(), Mode::Or);
    Exposed { frame: combine_scanline(whole_frame.areas(), drawn.areas(), Mode::Diff), update: combine_scanline(&[whole], kept.areas(), Mode::Diff) }
}

/// 前のウィンドウ `old` を、後のウィンドウとクライアント `new` へ大きさを変えずに動かしたときに描き直す枠の領域 (`update` は
/// 描き直しを待つ領域。クライアントとともに動く)。
///
/// # 契約
/// - 後: 前のウィンドウから後のウィンドウを除いた所と、動いた `update` の和 @test(moving_repaints_the_uncovered_and_pending_parts) @test(sake::guests formmove::the_default_host_matches_windows)
pub(super) fn moved(old: Rect, new: [Rect; 2], update: &Region) -> Region {
    let [window, client] = new;
    let uncovered = combine_scanline(&[area(old)], &[area(window)], Mode::Diff);
    let pending = update.offset(Point { x: i64::from(client.left), y: i64::from(client.top) });
    combine_scanline(uncovered.areas(), pending.areas(), Mode::Or)
}

/// 見えるまま動かせると測った、活性と様式のウィンドウか (`foreground` は前面で活性か、`menu` はメニューの行があるか)。
///
/// # 契約
/// - 拒む: 前面で活性でない、題名の欄が無いかポップアップか子かスクロールバーの様式かメニューの行のあるなら、その場合 @kani(user_reshape_style_case)
/// - 後: 測った形なら `Ok(())`
pub(super) const fn style_case(foreground: bool, style: u32, menu: bool) -> Result<(), User32Case> {
    if !foreground {
        return Err(User32Case::ReshapeInactive);
    }
    if !super::frame::captioned(style) || style & (super::frame::WS_POPUP | super::family::WS_CHILD | super::frame::WS_HSCROLL | super::frame::WS_VSCROLL) != 0 || menu {
        return Err(User32Case::ReshapeOtherStyle);
    }
    Ok(())
}

/// 見えるまま動かせると測った周りのウィンドウか (`children` は子があるか、`asked` は題名の欄のアイコンを尋ねたか、`covers` はこの
/// プロセスの他の見えるウィンドウに重なるか)。
///
/// # 契約
/// - 拒む: 子のある、アイコンをまだ尋ねていない、他の見えるウィンドウに重なるなら、その場合 @kani(user_reshape_around_case)
/// - 後: 測った形なら `Ok(())`
pub(super) const fn around_case(children: bool, asked: bool, covers: bool) -> Result<(), User32Case> {
    if children {
        return Err(User32Case::ReshapeWithChildren);
    }
    if !asked {
        return Err(User32Case::ReshapeBeforeIcons);
    }
    if covers {
        return Err(User32Case::ReshapeOverOwnWindow);
    }
    Ok(())
}

/// ウィンドウ `window` (`handle`) を見えるまま動かせると測ったか ([`style_case`] と [`around_case`])。
///
/// # 契約
/// - 拒む: 上の二つの拒む形なら、その場合 (他の見えるウィンドウは、大きさがあって前の長方形に重なるもの)
/// - 後: 測った形なら `Ok(())` @test(sake::guests formmove::the_default_host_matches_windows)
pub(super) fn reshape_case(user: &User, handle: Hwnd, window: &Window) -> Result<(), User32Case> {
    style_case(in_front(user, handle), window.style, window.menu.is_some())?;
    around_case(!window.children.is_empty(), user.caption_icons.of(handle).asked(), covers(user, handle, window))
}

/// 見えるウィンドウを `given` (左、上、幅、高さ) に置く (`flags` は [`MOVE_FLAGS`] か、左と上を見ない [`SIZE_FLAGS`] か、どれも見ない [`STAY_FLAGS`])。
///
/// # 契約
/// - 前: `flags` は [`MOVE_FLAGS`] か [`SIZE_FLAGS`] か [`STAY_FLAGS`] @caller
/// - 拒む: 無いウィンドウ、長方形を変えるときの [`reshape_case`] の拒む形、WM_GETMINMAXINFO の既定の範囲が大きさを変える形なら `End`
/// - 後: 移す先を覚えて、このモジュールの始めに書いた列を始めて TRUE @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 順序: 移す先を覚えてから列を始める
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn reshape(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, given: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let handle = Hwnd(hwnd);
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let now = window.window;
    let [x, y, _, _] = given;
    let [_, _, width, height] = if flags & SWP_NOSIZE == 0 { given } else { seq::position(now) };
    let (left, top) = if flags & SWP_NOMOVE == 0 { (x, y) } else { (now.left, now.top) };
    let target = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
    if target != now {
        reshape_case(ctx.dll(), handle, window).map_err(|case| unsupported(API, case))?;
    }
    begin(ctx, handle, given, flags)
}

/// [`reshape`] の列を、測った形の確かめをせずに始める (DirectDraw の排他の協調レベルは、様式によらず同じ列で画面を覆う。guest/ddwindow.golden)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、WM_GETMINMAXINFO の既定の範囲が大きさを変える形なら `End`
/// - 後: 移す先を覚えて列を始めて TRUE @test(sake::guests ddwindow::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, [i32; 4], u32) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, User>, handle: Hwnd, given: [i32; 4], flags: u32) -> Result<Reply, End> {
    const API: &str = "SetWindowPos";
    let thread = ctx.at().thread;
    let window = ctx.dll().window(handle.0).ok_or(unsupported(API, User32Case::MissingWindow))?;
    let (now, client) = (window.window, window.client());
    let [x, y, _, _] = given;
    let [_, _, width, height] = if flags & SWP_NOSIZE == 0 { given } else { seq::position(now) };
    let (left, top) = if flags & SWP_NOMOVE == 0 { (x, y) } else { (now.left, now.top) };
    let target = Rect { left, top, right: left.wrapping_add(width), bottom: top.wrapping_add(height) };
    let limits = super::frame::min_max(ctx.dll().desktop.screen(), super::frame::window_insets(API, super::frame::era(API, ctx.core())?, window)?);
    if super::frame::track(target, &limits) != Some(target) {
        return Err(unsupported(API, User32Case::MoveTracked));
    }
    ctx.dll_mut().placing.insert(handle, target);
    let mut steps = vec![positioning(handle, HWND_TOP, given, flags)];
    match relocation(MOVE_FLAGS, (now.left, now.top) != (left, top), now.size() != target.size()) {
        Relocation::Same => {
            steps.push(Step::Effect(Effect::Unplace(handle)));
            return seq::run(ctx, thread, steps, Done::Value(TRUE));
        }
        Relocation::Moved { placed: flags } => {
            steps.push(Step::CarryShown(handle));
            steps.push(placed(handle, flags));
        }
        Relocation::Sized { calc, placed: flags } => {
            steps.push(Step::Send(Send { hwnd: handle, message: WM_NCCALCSIZE, wparam: Param::Value(1), lparam: Param::CalcSize { hwnd: handle, after: 0, flags: calc }, check: Check::Resize(handle) }));
            steps.extend(repaint(handle, false));
            steps.push(Step::Send(Send { hwnd: handle, message: WM_WINDOWPOSCHANGED, wparam: Param::Value(0), lparam: Param::Reshaped { hwnd: handle, after: HWND_TOP, flags, since: client }, check: Check::Nothing }));
        }
    }
    steps.push(Step::Succeed);
    steps.push(Step::Effect(Effect::Arranged));
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 覚えた枠の領域の WM_NCPAINT と、更新の領域の WM_ERASEBKGND の段 (`row` はメニューの行があるか)。メニューの行を描いた後の
/// 最後のエラーは 0 (Windows 実機 guest/formstay.golden)。
///
/// # 契約
/// - 後: 上の二つの段と、メニューの行があればその間に最後のエラーを 0 にする段 @test(sake::guests formmove::the_default_host_matches_windows) @test(sake::guests formstay::the_default_host_matches_windows)
pub(super) fn repaint(hwnd: Hwnd, row: bool) -> Vec<Step> {
    let mut steps = vec![Step::Send(Send { hwnd, message: WM_NCPAINT, wparam: Param::Exposed(hwnd), lparam: Param::Value(0), check: Check::Nothing })];
    if row {
        steps.push(Step::Succeed);
    }
    steps.push(Step::Send(Send { hwnd, message: WM_ERASEBKGND, wparam: Param::UpdateDc, lparam: Param::Value(0), check: Check::Erase(hwnd) }));
    steps
}

/// 動かした見えるウィンドウの面を、ホストへ見せ直す (まだ描いていなければ何もしない)。
///
/// # 契約
/// - 後: 面があれば、描いた印を付けてホストへ見せる @test(a_resized_form_keeps_its_pixels)
fn show_again(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) {
    let (_, surfaces, env) = super::needs::surfaces(ctx);
    surfaces.redraw_same(hwnd);
    surfaces.present(&mut env.viewer(), hwnd);
}

/// 見えるウィンドウを、覚えた移す先へ大きさを変えずに運ぶ段。
///
/// # 契約
/// - 拒む: ウィンドウか移す先が無ければ内部の不変条件の違反
/// - 後: 移す先へ運び、面をホストへ見せ直す。描き直しを待つ領域があれば [`moved`] の領域を覚えて [`repaint`] の段、無ければ段は無い @test(sake::guests formmove::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 運んだ後で、ウィンドウが無いと分かる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Vec<Step>, End>)]
pub(super) fn carry_shown(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Vec<Step>, End> {
    let old = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?.window;
    let (user, surfaces, _) = super::needs::surfaces(ctx);
    super::moving::slide(user, surfaces, hwnd)?;
    show_again(ctx, hwnd);
    let window = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?;
    if window.update.is_empty() {
        return Ok(Vec::new());
    }
    let frame = moved(old, [window.window, window.client()], &window.update);
    ctx.dll_mut().exposed.insert(hwnd, frame);
    Ok(repaint(hwnd, false))
}

/// 画面の座標の領域 `region` のうち、ウィンドウ `hwnd` の全ての先祖のクライアントの中。
///
/// # 契約
/// - 後: 親の無いウィンドウなら `region`、子なら全ての先祖のクライアントとの重なり (Windows 実機 guest/formstay.golden の align: 縮んだ親の外の、子の前の枠は描かせない) @test(sake::guests formstay::the_default_host_matches_windows)
fn on_ancestors(user: &User, hwnd: Hwnd, region: Region) -> Region {
    let parent = |hwnd: Hwnd| match user.window(hwnd.0)?.family {
        super::Family::Child { parent, .. } => Some(parent),
        super::Family::Top | super::Family::Owned { .. } => None,
    };
    let mut left = region;
    let mut above = parent(hwnd);
    while let Some(next) = above {
        left = left.intersect(user.window(next.0).map_or_default(|window| area(window.client())));
        above = parent(next);
    }
    left
}

/// 見える子のあるウィンドウ `window` の大きさを、新しい更新の領域 `update` (クライアントの座標) で変えられるか。
///
/// # 契約
/// - 拒む: 見える子があって、描き直しを待つ領域があるか、新しい更新の領域が見える子に重なるなら、その場合
/// - 後: 測った形なら `Ok(())` @test(sake::guests formstay::the_default_host_matches_windows)
fn children_case(user: &User, window: &Window, update: &Region) -> Result<(), User32Case> {
    let on_screen = update.offset(Point { x: i64::from(window.client().left), y: i64::from(window.client().top) });
    for child in window.children.iter().filter_map(|child| user.windows.get(child)).filter(|child| child.visible()) {
        if !window.update.is_empty() {
            return Err(User32Case::ReshapeWhileDirty);
        }
        if !on_screen.intersect(area(child.window)).is_empty() {
            return Err(User32Case::ReshapeUncoversChild);
        }
    }
    Ok(())
}

/// 前面で活性の見えるウィンドウ `handle` の枠 (メニューの行) を、描き直して変えられるか。
///
/// # 契約
/// - 拒む: [`style_case`] (メニューの行は問わない) と [`around_case`] (子は問わない) の拒む形なら、その場合
/// - 後: 測った形なら `Ok(())` @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests formbare::the_default_host_matches_windows)
pub(super) fn reframe_case(user: &User, handle: Hwnd, window: &Window) -> Result<(), User32Case> {
    style_case(in_front(user, handle), window.style, false)?;
    around_case(false, user.caption_icons.of(handle).asked(), covers(user, handle, window))
}

/// ウィンドウ `handle` が前面で活性か。
///
/// # 契約
/// - 後: 上の答え @test(sake::guests formmove::the_default_host_matches_windows)
fn in_front(user: &User, handle: Hwnd) -> bool {
    user.desktop.activation.focused() && user.desktop.activation.active() == Some(handle) && !user.desktop.activation.behind()
}

/// ウィンドウ `window` (`handle`) が、このプロセスの他の見えるウィンドウに重なるか。
///
/// # 契約
/// - 後: 大きさがあって長方形の重なる、親の無い見えるウィンドウがあれば真 @test(sake::guests formmove::the_default_host_matches_windows)
fn covers(user: &User, handle: Hwnd, window: &Window) -> bool {
    user.windows.iter().any(|(other, entry)| {
        *other != handle && entry.visible() && super::family::listed(entry.family) && !area(entry.window).intersect(area(window.window)).is_empty()
    })
}

/// WM_NCCALCSIZE の答え `client` で、見えるウィンドウの大きさを変える (移す先は `rect`)。
///
/// # 契約
/// - 拒む: ウィンドウの DC を渡したままの長方形の変化 (長方形が同じ枠の描き直しは受け、渡した DC はそのまま描ける @test(sake::guests drawbar::the_default_host_matches_windows))、[`children_case`] の拒む形なら `End`。ウィンドウが無ければ内部の不変条件の違反
/// - 後: ウィンドウとクライアントを替えて子孫をクライアントの左上と共に運び、面の描いてある所を左上をそろえて写し、更新の領域を [`resized`] にして枠の領域を覚え、面をホストへ見せ直す @test(sake::guests formmove::the_default_host_matches_windows) @test(a_resized_form_keeps_its_pixels)
/// - 失敗: 変えうる ctx — 移した後でウィンドウが無いと分かる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Rect, Rect) -> Result<(), End>)]
pub(super) fn resize(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, rect: Rect, client: Rect) -> Result<(), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("移すウィンドウが無い"))?;
    if [window.window, window.client()] != [rect, client] && ctx.dll().dcs.any_of(hwnd) {
        return Err(unsupported("SetWindowPos", User32Case::ReshapeWithDc));
    }
    let exposed = resized([window.window, window.client()], [rect, client], &window.update);
    children_case(ctx.dll(), window, &exposed.update).map_err(|case| unsupported("SetWindowPos", case))?;
    let (user, surfaces, _) = super::needs::surfaces(ctx);
    user.place(surfaces, hwnd, rect, client).ok_or(state("移すウィンドウが無い"))?;
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("移すウィンドウが無い"))?;
    window.size_pending = false;
    window.update.replace(exposed.update);
    let frame = on_ancestors(ctx.dll(), hwnd, exposed.frame);
    ctx.dll_mut().exposed.insert(hwnd, frame);
    show_again(ctx, hwnd);
    Ok(())
}
