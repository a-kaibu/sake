//! ボタンが離れるのを待つ輪の、持ち主の分かれ目 (一覧と ScrollBar)。

use kome::{Instant, ThreadId};
use sake::end::End;
use sake::win::Reply;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;

use crate::message::{Filter, Message, Target as Wanting};
use crate::retrieve::{How, Out, Retrieve};
use crate::{Role, User};

/// `hwnd` が ScrollBar か。
pub(super) fn scroll(user: &User, hwnd: Hwnd) -> bool {
    matches!(user.roles.of(hwnd), Role::Control(control) if matches!(control.kind, super::Kind::ScrollBar { .. }))
}

/// システムのタイマー (キャレットの点滅と ScrollBar の繰り返し) の、`filter` が選ぶ最も近い時刻。
///
/// # 契約
/// - 後: 二つの早い方、どちらも無ければ `None` @test(sake::guests richja::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn system_due(user: &User, thread: ThreadId, filter: Filter) -> Option<Instant> {
    super::caret::due(user, thread, filter).into_iter().chain(super::scrollbar::track::repeat_due(user, thread, filter)).min()
}

/// 時刻の来たシステムのタイマーの WM_SYSTIMER を取り出す。
///
/// # 契約
/// - 後: 点滅、次に繰り返しの順で、時刻の来たものを一つ @test(sake::guests richja::the_default_host_matches_windows) @test(sake::guests scrollmsg::the_default_host_matches_windows)
pub(crate) fn take_system(user: &mut User, thread: ThreadId, filter: Filter, remove: bool, now: Instant) -> Option<Message> {
    super::caret::take_blink(user, thread, filter, remove, now).or_else(|| super::scrollbar::track::take_repeat(user, thread, filter, remove, now))
}

/// 押し方の輪の次の取り出し (どのメッセージも取り出し、無ければ待つ)。
///
/// # 契約
/// - 後: 取り出しの答え @test(sake::guests listclick::the_default_host_matches_windows)
pub(crate) fn next(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, hwnd: Hwnd) -> Result<Reply, End> {
    let filter = Filter { target: Wanting::Any, range: None };
    crate::retrieve::retrieve_with(ctx, thread, Retrieve::new(Out::Press(hwnd), filter, How::Get))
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
