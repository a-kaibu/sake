//! 画面に出した一覧の古くなった所と WM_SETREDRAW ([`sake_user32_core::listview::repaint`])。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::invalidate::Change;
use sake_user32_core::listview::repaint::{self, Redraw, Resumed, Stale, Waiting};

use super::{API, state_of};
use crate::User;
use crate::seq::{self, Step};

/// 画面に出した一覧の古くなった所の描き直しを、消去と共に求める。描き直しを止めていれば覚えるだけ。
///
/// # 契約
/// - 拒む: 一覧が無ければ `End`
/// - 後: 見えない一覧とクライアントに見えない所は変えず、他はその長方形を更新の領域に足す @test(sake::guests listredraw::the_default_host_matches_windows)
pub(super) fn stale(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Stale) -> Result<(), End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if let Redraw::Off(parts) = &mut list.redraw {
        parts.push(part);
        return Ok(());
    }
    invalidate(ctx, hwnd, part)
}

fn invalidate(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Stale) -> Result<(), End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client().size();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(area) = list.stale_area(sake_geom::Size { width, height }, part) else { return Ok(()) };
    crate::validate::change(ctx, hwnd, &[area], Change::Add { erase: true })
}

/// 待っている更新の領域。
fn waiting(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Waiting, End> {
    let whole = sake_gdi32::surface::Region::rect(seq::window_bounds(ctx, hwnd)?);
    let update = &ctx.dll().paints.get(hwnd).ok_or(sake::win::state("描く一覧が無い"))?.update;
    Ok(if update.is_empty() {
        Waiting::Nothing
    } else if update.areas().iter().fold(whole, |left, area| left.without(*area)).is_empty() {
        Waiting::Whole
    } else {
        Waiting::Part
    })
}

/// 一覧 `hwnd` が描き直しを止めて全体の描き直しを待っていて、`message` を後でまとめて描くなら真。
///
/// # 契約
/// - 拒む: 一覧が無ければ `End`
/// - 後: [`repaint::deferred`] のメッセージで、全体を待っていれば真 @test(sake::guests listredraw::the_default_host_matches_windows)
pub(super) fn defers(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32) -> Result<bool, End> {
    let off = matches!(state_of(ctx.dll_mut(), hwnd)?.redraw, Redraw::Off(_));
    Ok(off && repaint::deferred(message) && waiting(ctx, hwnd)? == Waiting::Whole)
}

/// 見える一覧の WM_SETREDRAW。
///
/// # 契約
/// - 拒む: [`repaint::resumed`] の拒むものなら `End`
/// - 後: FALSE は描き直しを止め、TRUE は止めている間の分を [`repaint::resumed`] の通りに描き直して 0 @test(sake::guests listredraw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 再開した後で止まる
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, on: bool) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if !on {
        if list.redraw == Redraw::On {
            list.redraw = Redraw::Off(Vec::new());
        }
        return Ok(Reply::Return(0));
    }
    let Redraw::Off(parts) = std::mem::take(&mut list.redraw) else { return Ok(Reply::Return(0)) };
    let waiting = waiting(ctx, hwnd)?;
    let Resumed { stale, paint } = repaint::resumed(parts, waiting).map_err(|case| unsupported(API, case))?;
    for part in stale {
        invalidate(ctx, hwnd, part)?;
    }
    seq::answering(ctx, if paint { vec![Step::Paint(hwnd)] } else { Vec::new() }, 0)
}
