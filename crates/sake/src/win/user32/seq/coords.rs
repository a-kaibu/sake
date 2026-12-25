//! 列の段が見る、ウィンドウのクライアントの範囲と更新の領域。

use crate::end::End;
use crate::win::state;
use crate::win::user32::{Hwnd, User};

/// ウィンドウのクライアントの全体 (クライアントの座標)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: クライアントの全体 (クライアントの座標)
/// - 失敗: 何も変えない
pub(in crate::win::user32) fn window_bounds(ctx: &crate::win::ctx::Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<crate::win::gdi32::surface::Area, End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client().size();
    Ok(crate::win::gdi32::surface::Area::at(0, 0, i64::from(width), i64::from(height)))
}

/// WM_PAINT を送るウィンドウか: 見えていて、更新の領域がある。
///
/// # 契約
/// - 拒む: 無いか隠れたウィンドウは偽
/// - 後: 見えて更新の領域が空でなければ真 @test(sake::guests bootdlg::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) fn needs_paint(user: &User, hwnd: Hwnd) -> bool {
    crate::win::user32::family::shown(user, hwnd) && user.window(hwnd.0).is_some_and(|window| !window.update.is_empty())
}
