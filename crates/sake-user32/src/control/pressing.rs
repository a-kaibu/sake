//! ボタンが離れるのを待つ輪の、持ち主の分かれ目 (一覧と ScrollBar)。

use kome::ThreadId;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use crate::message::Message;
use crate::{Role, User};

/// `hwnd` が ScrollBar か。
fn scroll(user: &User, hwnd: Hwnd) -> bool {
    matches!(user.roles.of(hwnd), Role::Control(control) if matches!(control.kind, super::Kind::ScrollBar { .. }))
}

/// 取り出しへ進む。
///
/// # 契約
/// - 後: ScrollBar は棒の、他は一覧の輪 @test(sake::guests scrollmsg::the_default_host_matches_windows) @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn awaiting(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    if scroll(ctx.dll(), hwnd) {
        return super::scrollbar::track::awaiting(ctx, thread, hwnd);
    }
    crate::inherited::listview::awaiting(ctx, thread, hwnd)
}

/// 取り出した `message` を渡す。
///
/// # 契約
/// - 後: ScrollBar は棒の、他は一覧の輪 @test(sake::guests scrollmsg::the_default_host_matches_windows) @test(sake::guests listdrag::the_default_host_matches_windows)
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd, message: Message) -> Result<Reply, End> {
    if scroll(ctx.dll(), hwnd) {
        return super::scrollbar::track::deliver(ctx, thread, hwnd, message);
    }
    crate::inherited::listview::deliver(ctx, thread, hwnd, message)
}
