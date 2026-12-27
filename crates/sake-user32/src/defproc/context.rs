//! 右のボタンが離れたときに出す WM_CONTEXTMENU ([`super`])。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_user32_core::listview::mouse;

use super::WM_CONTEXTMENU;
use crate::seq::{self, Done, Send, Step, Words};
use crate::{Hwnd, Point, Rect, User};

/// `hwnd` へ、クライアントの点 `lparam` を画面の座標にした WM_CONTEXTMENU を送る。
///
/// # 契約
/// - 拒む: 列を始められなければ `End`
/// - 後: 送り終えて 0 @test(sake::guests listclick::the_default_host_matches_windows)
pub(super) fn menu_after_right_button(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, lparam: u32, client: Rect) -> Result<Reply, End> {
    let screen = mouse::on_screen(Point { x: client.left, y: client.top }, mouse::position(lparam));
    let lparam = crate::input::point_lparam(screen);
    seq::run(ctx, thread, vec![Step::Send(Send::values(hwnd, Words { message: WM_CONTEXTMENU, wparam: hwnd.0, lparam }))], Done::Value(0))
}
