//! 枠を渡した位置のまま変えられるウィンドウの形 (SetMenu・DrawMenuBar)。

use super::framable;
use crate::cases::User32Case;
use crate::family::{Family, WS_CHILD};
use crate::frame::{WS_POPUP, captioned};
use crate::{Hwnd, User};
use sake::end::End;
use sake::win::api::{At, unsupported};
use sake::win::ctx::Ctx;

/// 枠を描き直す形を測った、前面のアプリの後ろにあってもよい見えるウィンドウか: 呼んだスレッドの活性の、題名の欄とメニューの行のある
/// ポップアップで、もうアイコンを尋ねていて、見える子が無い (体験版 4025 の初めての起動、guest/drawbar.golden)。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests drawbar::the_default_host_matches_windows)
fn frame_redrawn(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    let user = ctx.dll();
    user.window(hwnd).is_some_and(|window| {
        let form = window.style & (WS_CHILD | WS_POPUP) == WS_POPUP && captioned(window.style) && crate::menu::init::has_row(user, Hwnd(hwnd));
        let settled = window.visible() && user.caption_icons.of(Hwnd(hwnd)).asked() && user.desktop.activation.active() == Some(Hwnd(hwnd));
        window.thread == at.thread && form && settled && !window.children.iter().any(|child| user.window(child.0).is_some_and(crate::Window::visible))
    })
}

/// 枠 (メニューの行を含む) の点が画面に一つも無い、呼んだスレッドの見えるウィンドウで、枠を変えてもアイコンを尋ねないか。描き直す
/// 枠が無いので、隠れたウィンドウと同じく WM_NCPAINT も WM_ERASEBKGND も送らない (画面の全体へ広げた体験版 2199 の
/// ウィンドウ、guest/fullwin.golden の widebar。枠もメニューも無い全画面の体験版 4025 のポップアップ、guest/fulldraw.golden の bar)。
///
/// # 契約
/// - 後: 上の形で、メニューがあるか題名の欄の無いものなら真 @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests fulldraw::the_default_host_matches_windows)
fn framed_off_screen(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    ctx.dll().window(hwnd).is_some_and(|window| {
        let measured = if ctx.dll().bars.has(Hwnd(hwnd)) { ctx.dll().caption_icons.of(Hwnd(hwnd)).asked() } else { !captioned(window.style) };
        window.thread == at.thread && window.visible() && measured && crate::grow::frame_hidden(window, ctx.dll().desktop.screen())
    })
}

/// 画面の全体にした、題名の欄もメニューも無い、呼んだスレッドの見えるウィンドウか (全画面の装置の窓。クライアントに前の枠の幅が
/// 残っていて、取り出した知らせで枠を計算し直す。guest/d3d8full.golden の accepted)。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests d3d8full::the_default_host_matches_windows)
pub(super) fn covers_screen(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    let screen = crate::desktop::desktop_rect(ctx.dll().desktop.screen());
    ctx.dll().window(hwnd).is_some_and(|window| window.thread == at.thread && window.visible() && !ctx.dll().bars.has(Hwnd(hwnd)) && !captioned(window.style) && window.window == screen)
}

/// このプロセスの持ち主にした箱が前面にある間の、呼んだスレッドの見える持ち主で、もうアイコンを尋ねたか。枠は後ろにあっても
/// 活性のときと同じ順で描き直す (Castle of the Winds の遊びの画面、guest/maxbar.golden の behind_box)。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests maxbar::the_default_host_matches_windows)
fn behind_own_box(ctx: &Ctx<'_, '_, User>, at: At, hwnd: u32) -> bool {
    let user = ctx.dll();
    let active = user.desktop.activation.active().and_then(|active| user.window(active.0));
    let owns_active = active.is_some_and(|active| matches!(active.family, Family::Owned { owner } if owner == Hwnd(hwnd)));
    let settled = user.window(hwnd).is_some_and(|window| window.thread == at.thread && window.visible()) && user.caption_icons.of(Hwnd(hwnd)).asked();
    owns_active && settled && !user.desktop.activation.behind()
}

/// ウィンドウ `hwnd` の枠を、渡した位置のまま [`MENU_REFRAME`] の形で変えられるか確かめる。
///
/// # 契約
/// - 拒む: 枠の見えない見えるウィンドウ ([`framed_off_screen`])・枠を描き直すポップアップ ([`frame_redrawn`])・画面の全体にしたウィンドウ ([`covers_screen`])・持ち主にした箱の後ろの持ち主 ([`behind_own_box`]) の他の、[`framable`] の拒むウィンドウなら `End`
/// - 後: 枠を変える列を始められる @test(sake::guests fulldraw::the_default_host_matches_windows) @test(sake::guests drawbar::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows) @test(sake::guests maxbar::the_default_host_matches_windows)
pub(super) fn reframable_in_place(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<(), End> {
    let at = ctx.at();
    if framed_off_screen(ctx, at, hwnd) || frame_redrawn(ctx, at, hwnd) || covers_screen(ctx, at, hwnd) || behind_own_box(ctx, at, hwnd) {
        return Ok(());
    }
    framable(ctx, api, at, hwnd)
}

/// ウィンドウ `handle` の WM_NCPAINT がメニューの行を非活性の色で描くか。活性のウィンドウは活性の色、持ち主にした箱の後ろの持ち主は
/// 非活性の色 (項目の状態が ODS_INACTIVE、guest/maxbar.golden の behind_box)。
///
/// # 契約
/// - 拒む: 活性でなく、[`behind_own_box`] の形でもないウィンドウなら `api` の `End`
/// - 後: 非活性の色で描くなら真 @test(sake::guests maxbar::the_default_host_matches_windows) @test(sake::guests showframed::the_default_host_matches_windows)
pub(crate) fn inactive_row(ctx: &Ctx<'_, '_, User>, api: &'static str, handle: Hwnd) -> Result<bool, End> {
    let inactive = ctx.dll().desktop.activation.active() != Some(handle);
    if inactive && !behind_own_box(ctx, ctx.at(), handle.0) {
        return Err(unsupported(api, User32Case::NcPaintInactiveWithMenu));
    }
    Ok(inactive)
}

/// ウィンドウ `hwnd` のメニューを SetMenu で替えられるか確かめる。持ち主にした箱の後ろの持ち主は DrawMenuBar と同じ順で描き直す
/// (guest/maxbar.golden の set_behind)。
///
/// # 契約
/// - 拒む: [`behind_own_box`] の形でなく、[`framable`] の拒むウィンドウなら `End`
/// - 後: 枠を変える列を始められる @test(sake::guests maxbar::the_default_host_matches_windows) @test(sake::guests setmenu::the_default_host_matches_windows)
pub(super) fn reframable_by_set_menu(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<(), End> {
    let at = ctx.at();
    if behind_own_box(ctx, at, hwnd) {
        return Ok(());
    }
    framable(ctx, api, at, hwnd)
}
