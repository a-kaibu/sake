//! 取り出したメッセージを渡す。

use sake::end::End;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, access_violation};
use sake_user32_core::clicks::clears_error;
use sake_user32_core::retrieving::Taken;
use kome::ThreadId;

use super::{How, Out, Retrieve};
use crate::User;
use crate::cases::User32Case;
use crate::input::raw::Raw;
use crate::queue::Last;
use crate::{Message, WM_QUIT};

/// 取り出したメッセージと一緒に列へ覚えるもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Carried {
    /// 付け足しの値 (GetMessageExtraInfo)。
    pub(super) extra: u32,
    /// 取り除いた WM_INPUT のハンドルと中身 (GetRawInputData)。
    pub(super) raw: Option<(u32, Raw)>,
}

/// 入力でないメッセージ: 付け足しの値は 0 (guest/rawmsg.golden の extra.noremove・extra.remove・extra.timer)。
pub(super) const PLAIN: Carried = Carried { extra: 0, raw: None };

/// 取り出したメッセージを書いて返す。書けなければ例外。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: メッセージの時刻と位置と付け足しの値を覚え ([`Last`])、取り除く取り出しは前の WM_INPUT の中身を忘れる。渡し先がモーダルのダイアログならその輪へ渡す。ゲストならメッセージを書き、GetMessage は WM_QUIT でないか、PeekMessage は TRUE を返す ([`clears_error`] なら最後のエラーは 0)。書けなければ access violation @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests rawmsg::the_default_host_matches_windows)
pub(super) fn deliver(ctx: &mut Ctx<'_, '_, User>, thread: ThreadId, retrieve: Retrieve, message: Message, carried: Carried) -> Result<Reply, End> {
    let queue = crate::msg::queue(ctx.dll_mut(), thread)?;
    queue.last = Last::taken(message.time, message.pt, carried.extra);
    if retrieve.removes() {
        let raws = &mut ctx.dll_mut().raws;
        match carried.raw {
            Some(raw) => raws.insert(thread, raw),
            None => raws.remove(&thread),
        };
    }
    let msg = match retrieve.out {
        Out::Guest(msg) => msg,
        Out::Dialog(hwnd) => {
            if ctx.dll().local.hooks.fetches(thread) {
                return Err(unsupported("GetMessageA", User32Case::HookDialogLoop));
            }
            return crate::dialog::modal::deliver(ctx, thread, hwnd, message);
        }
        Out::Menu => return crate::menu::tracking::deliver(ctx, thread, message),
        Out::Press(hwnd) => return crate::control::pressing::deliver(ctx, thread, hwnd, message),
    };
    let eip = ctx.at().eip;
    if let Err(fault) = abi::write_bytes(ctx.core().process, ctx.env(), msg.at(), &message.to_bytes(msg.width())).or_fault()? {
        return Ok(Reply::Raise(access_violation(eip, fault)));
    }
    let taken = crate::hook::Taken { msg, get: matches!(retrieve.how, How::Get), removed: retrieve.removes() };
    crate::hook::fetched(ctx, thread, taken, message)
}

/// 書いたメッセージ `message` を返す: GetMessage は WM_QUIT でないか、PeekMessage は TRUE。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: [`clears_error`] なら最後のエラーは 0 @test(sake::guests charmsg::the_default_host_matches_windows) @test(sake::guests hookown::the_default_host_matches_windows)
pub(in super::super) fn taken(ctx: &mut Ctx<'_, '_, User>, message: u32, get: bool, removed: bool) -> Result<Reply, End> {
    let value = if get { u32::from(message != WM_QUIT) } else { TRUE };
    if clears_error(message, if removed { Taken::Removed } else { Taken::Left }) {
        return ctx.fail(WinError::SUCCESS, value);
    }
    Ok(Reply::Return(value))
}
