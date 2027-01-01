//! 見える子のあるウィンドウの大きさを変えられる形。

use sake_geom::Point;
use sake_gdi32::surface::Region;
use crate::cases::User32Case;
use crate::frame::WS_MAXIMIZE;
use crate::grow::area;
use crate::{Hwnd, User, Window};

/// 見える子のあるウィンドウ `window` の大きさを、新しい更新の領域 `update` (クライアントの座標) で変えられるか。
///
/// # 契約
/// - 拒む: 見える子があって、描き直しを待つ領域があるか、新しい更新の領域が見える子に重なるなら、その場合 (描き直しを待つ子で、親の中の見える子の列を使うものは受ける)
/// - 後: 測った形なら `Ok(())` @test(sake::guests formstay::the_default_host_matches_windows) @test(sake::guests movedirty::the_default_host_matches_windows)
pub(super) fn children_case(user: &User, hwnd: Hwnd, update: &Region) -> Result<(), User32Case> {
    let window = user.window(hwnd.0).ok_or(User32Case::ReshapeWhileDirty)?;
    let on_screen = update.offset(Point { x: i64::from(window.client().left), y: i64::from(window.client().top) });
    // 描き直しを待っていた子は、見える子も描き直す列 ([`crate::exposure::resized`]、guest/movedirty.golden の dirty) が受ける。
    // その場で描かない子は、子孫も次の WM_PAINT で描く (guest/listgrow.golden の edged.dirty)。
    if crate::child::shift::shown::deferred(user, hwnd) || user.dirty(hwnd) && crate::child::shift::shown::repaints(user, hwnd, window.window).is_some() {
        return Ok(());
    }
    for child in window.children.iter().filter_map(|child| user.windows.get(child)).filter(|child| child.visible()) {
        if user.dirty(hwnd) {
            return Err(User32Case::ReshapeWhileDirty);
        }
        if !on_screen.intersect(area(child.window)).is_empty() {
            return Err(User32Case::ReshapeUncoversChild);
        }
    }
    Ok(())
}

/// ウィンドウ `window` が、見える子のある最大化したウィンドウか。
///
/// # 契約
/// - 後: 上の形なら真 @test(sake::guests maxbar::the_default_host_matches_windows) @test(sake::guests formbare::the_default_host_matches_windows)
pub(super) fn zoomed_over_children(user: &User, window: &Window) -> bool {
    window.style & WS_MAXIMIZE != 0 && window.children.iter().filter_map(|child| user.windows.get(child)).any(Window::visible)
}
