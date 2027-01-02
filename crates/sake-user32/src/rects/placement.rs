//! SetWindowPlacement。

use sake_user32_core::showwindow::SW_SHOWNORMAL;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_geom::Rect;
use sake_user32_core::iconic::{Asked, Placed, Placing, hidden_target};

use crate::User;
use crate::seq::Step;

const API: &str = "SetWindowPlacement";
/// WINDOWPLACEMENT の長さ。
const LENGTH: u32 = 44;

/// `SetWindowPlacement`。長さの違う構造体は ERROR_INVALID_PARAMETER で FALSE。見えない最上位のウィンドウは MoveWindow と同じに
/// 移し、SW_SHOWNORMAL ならその列の次に見せる。
pub(crate) fn set_window_placement(ctx: &mut Ctx<'_, '_, User>, (hwnd, placement): (Hwnd, Va)) -> Result<Reply, End> {
    let [length, flags, show, a, b, c, d, left, top, right, bottom] = match ctx.read_or_raise::<[u32; 11]>(placement)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if length != LENGTH {
        ctx.set_last_error(WinError::INVALID_PARAMETER)?;
        return Ok(Reply::Return(0));
    }
    let normal = Rect { left: left.cast_signed(), top: top.cast_signed(), right: right.cast_signed(), bottom: bottom.cast_signed() };
    let asked = Asked { flags, show, ends: [a, b, c, d], normal };
    if let Err(reply) = crate::api::own_window_or_fail(ctx, API, hwnd.0)? {
        return Ok(reply);
    }
    let Placing { given, show } = hidden_target(Placed { windows: &ctx.dll().windows, hwnd }, asked).map_err(|case| unsupported(API, case))?;
    let then = show.then_some(Step::ShowAsync { hwnd, command: SW_SHOWNORMAL });
    crate::moving::move_hidden(ctx, API, hwnd, given, crate::place::MOVE_FLAGS, then)
}
