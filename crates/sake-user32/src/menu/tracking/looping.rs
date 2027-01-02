//! 追跡の中のメッセージの輪: 取り出したメッセージを追跡に渡し、暇なら WM_ENTERIDLE を送る。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use kome::ThreadId;
use sake_geom::Point;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::dialog::modal::WM_ENTERIDLE;
use sake_user32_core::popup::Layout;
use sake_user32_core::track::{self, Event, Looped, Opened, Pointer, Spot, looped, virtual_key};

use super::{API, Opening, advance, bar_items, feed, tracking, tracking_mut};
use crate::cases::User32Case;
use crate::msg::Dispatcher;
use crate::seq::{Send, Step, Words};
use crate::{Message, User};

/// MSGF_MENU。
const MSGF_MENU: u32 = 2;

/// 追跡の輪がメッセージを取り出せなくなった: 前のメッセージからまだなら、持ち主へ WM_ENTERIDLE を送る段。
pub(crate) fn idle(user: &mut User, thread: ThreadId) -> Option<Step> {
    let entry = user.tracking.get_mut(&thread)?;
    if entry.idled {
        return None;
    }
    entry.idled = true;
    // 行だけを選んでいるときの lParam は 0 (guest/menubar.golden)。
    let menu_window = entry.popups.last().map(|popup| popup.hwnd.0).absent(Absent::Empty, 0);
    Some(Step::Send(Send::values(entry.owner, Words { message: WM_ENTERIDLE, wparam: MSGF_MENU, lparam: menu_window })))
}

/// 取り出したメッセージ `message` を追跡の輪として扱う。
///
/// # 契約
/// - 拒む: WM_QUIT と左の他のボタン、測っていない操作
/// - 後: キーとマウスは追跡に渡し、他は宛先の手続きへ送る。どちらも [`advance`] へ続く
pub(crate) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, message: Message) -> Result<Reply, End> {
    tracking_mut(ctx.dll_mut(), thread)?.idled = false;
    let event = match looped(&message) {
        Looped::Quit => return Err(unsupported(API, User32Case::PopupMenuQuit)),
        Looped::KeyDown => {
            let key = virtual_key(crate::message::words(API, message)?.wparam);
            if key.is_none() {
                crate::input::api::translate(ctx, message)?;
            }
            key.map(Event::Key)
        }
        Looped::Nothing => None,
        Looped::Char(character) => Some(Event::Char(character)),
        Looped::Pointer(pointer) => {
            let spot = pointed(ctx, thread, message)?;
            Some(match pointer {
                Pointer::Move => Event::Move(spot),
                Pointer::Press => Event::Press(spot),
                Pointer::Release => Event::Release(spot),
            })
        }
        Looped::AltKey => return Err(unsupported(API, User32Case::PopupMenuAltKey)),
        Looped::OtherButton => return Err(unsupported(API, User32Case::PopupMenuOtherButton)),
        Looped::Dispatch => {
            return match crate::msg::dispatch(ctx, message, Dispatcher::Menu)? {
                Reply::Return(_) => advance(ctx, thread),
                reply @ (Reply::Return64(_) | Reply::ReturnSingle(_) | Reply::Block(_) | Reply::Ended | Reply::Raise(_) | Reply::Call(_) | Reply::Seh(_) | Reply::Fiber(_)) => Ok(reply),
            };
        }
    };
    if let Some(event) = event {
        feed(ctx, thread, event)?;
    }
    advance(ctx, thread)
}

/// メッセージの位置の指す所。
fn pointed(ctx: &Ctx<'_, '_, User>, thread: ThreadId, message: Message) -> Result<Spot, End> {
    let entry = tracking(ctx.dll(), thread)?;
    let bar = match entry.opening() {
        Opening::Bar => bar_items(ctx, entry.owner)?,
        Opening::Popup { .. } => Vec::new(),
    };
    let mut placed = Vec::new();
    for popup in &entry.popups {
        let window = ctx.dll().window(popup.hwnd.0).ok_or(state("メニューのウィンドウが無い"))?.window;
        let rows = popup.rows.clone();
        placed.push((Point { x: window.left, y: window.top }, Layout::of(window, rows)));
    }
    let opened: Vec<_> = placed.iter().map(|(origin, layout)| Opened { origin: *origin, layout }).collect();
    Ok(track::spot(Point { x: message.pt.x, y: message.pt.y }, &opened, &bar))
}
