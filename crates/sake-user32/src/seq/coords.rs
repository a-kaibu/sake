//! 列の段が見る、ウィンドウのクライアントの範囲と更新の領域。

use sake_geom::{Point, Size};
use sake::end::End;
use sake::win::state;
use crate::{Hwnd, User};

/// ウィンドウのクライアントの全体 (クライアントの座標)。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `End`
/// - 後: クライアントの全体 (クライアントの座標)
/// - 失敗: 何も変えない
pub(crate) fn window_bounds(ctx: &sake::win::ctx::Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<sake_gdi32::surface::Area, End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(state("ウィンドウが無い"))?.client().size();
    Ok(sake_gdi32::surface::Area::at(Point { x: 0, y: 0 }, Size { width: i64::from(width), height: i64::from(height) }))
}

/// WM_PAINT を送るウィンドウか: 見えていて、更新の領域がある。
///
/// # 契約
/// - 拒む: 無いか隠れたウィンドウは偽
/// - 後: 見えて更新の領域が空でなければ真 @test(sake::guests bootdlg::the_default_host_matches_windows)
#[must_use]
pub(crate) fn needs_paint(user: &User, hwnd: Hwnd) -> bool {
    crate::family::shown(user, hwnd) && user.window(hwnd.0).is_some_and(|window| !window.update.is_empty())
}
