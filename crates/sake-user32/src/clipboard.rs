//! クリップボード (user32 の OpenClipboard・EmptyClipboard・SetClipboardData・GetClipboardData など)。
//!
//! Windows 実機 (guest/clipboard.golden・clipboard2.golden) で測った規則:
//! - 開いたスレッドだけが閉じる・空にする・置く・取る・数え上げる (他は ERROR_CLIPBOARD_NOT_OPEN)。形式の有無・数・
//!   優先順位・持ち主・通し番号は開かずに問える。開いた窓かスレッドが無くなれば閉じる。
//! - 空にすると前の持ち主に WM_DESTROYCLIPBOARD を送り、開いた窓が持ち主になる。
//! - 閉じるときに中身が変わっていれば、文字の形式があれば CF_LOCALE と無い文字の形式を足し ([`text`])、見る窓に
//!   WM_DRAWCLIPBOARD を送り、知らせる窓に WM_CLIPBOARDUPDATE を投函する。
//! - 遅い描画 (NULL) の形式は、取るときに持ち主へ WM_RENDERFORMAT を送る。持ち主を壊すと WM_DESTROY の前に
//!   WM_RENDERALLFORMATS を送り、描かなかった形式を外す。
//! - 置いた手は中身を空にするか替えるまで同じ手のまま取れる。足した形式は取るたびに新しい手になる。
//!
//! ホストのクリップボードとは繋がっていない (ゲストのプロセスの中だけ)。GDI の手を置く形式は `Unsupported`。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use kome::ThreadId;

use sake::end::End;
use sake::win::api::{Api, unsupported};
use crate::then::UserThen;
use sake::win::callback::Arg;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::{Reply, state};

use super::api::send;
use super::{Hwnd, TickCount};

mod asked;
#[cfg(kani)]
mod proofs;

use sake_user32_core::clipask;
use sake_user32_core::clipboard::{self as core_board};
use sake_user32_core::clipcalls::WM_DRAWCLIPBOARD;
use sake_user32_core::clipcalls::chain::{ChangeClipboardChain, CloseClipboard, EmptyClipboard, SetClipboardViewer};
use sake_user32_core::clipcalls::data::{GetClipboardData, SetClipboardData};

/// 全てのプロセスで一つのクリップボード。
pub(crate) type Board = core_board::Board<ThreadId, Hwnd>;
/// クリップボードの中身が変わったことの知らせ。
pub type Notice = core_board::Notice<Hwnd>;

/// クリップボードの関数。
pub static APIS: [Api; 19] = [
    row!(User32, "OpenClipboard", pure(asked::opening) clipask::open),
    row!(User32, "CloseClipboard", step(asked::clip) CloseClipboard),
    row!(User32, "EmptyClipboard", step(asked::clip) EmptyClipboard),
    row!(User32, "SetClipboardData", step(asked::clip) SetClipboardData),
    row!(User32, "GetClipboardData", step(asked::clip) GetClipboardData),
    row!(User32, "IsClipboardFormatAvailable", pure(asked::board) clipask::is_format_available),
    row!(User32, "CountClipboardFormats", narrow pure(asked::board) clipask::count_formats, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "EnumClipboardFormats", narrow pure(asked::board) clipask::enum_formats, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetPriorityClipboardFormat", narrow pure(asked::list) clipask::priority_format, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardFormatNameA", narrow pure(asked::names) clipask::format_name_a, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardFormatNameW", pure(asked::names) clipask::wide::format_name_w),
    row!(User32, "GetClipboardSequenceNumber", narrow pure(asked::board) clipask::sequence_number, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClipboardOwner", narrow pure(asked::board) clipask::owner, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetOpenClipboardWindow", narrow pure(asked::board) clipask::open_window, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SetClipboardViewer", step(asked::clip) SetClipboardViewer),
    row!(User32, "GetClipboardViewer", narrow pure(asked::board) clipask::viewer, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ChangeClipboardChain", step(asked::clip) ChangeClipboardChain),
    row!(User32, "AddClipboardFormatListener", pure(asked::listeners) clipask::add_listener),
    row!(User32, "RemoveClipboardFormatListener", pure(asked::listeners) clipask::remove_listener),
];

/// 終わるスレッド `thread` をクリップボードから外す ([`User::thread_exited`] の前に呼ぶ)。知らせる相手のいる変化があったか。
///
/// # 契約
/// - 後: そのスレッドとそのウィンドウはクリップボードを開いても持ってもいない。見る窓か知らせる窓に知らせる変化があれば真 @test(sake::guests clipboard::the_default_host_matches_windows)
pub(crate) fn thread_quits(user: &mut User, thread: ThreadId) -> bool {
    let mut owned: Vec<Hwnd> = Vec::new();
    for (hwnd, window) in &user.windows {
        if window.thread == thread {
            owned.push(*hwnd);
        }
    }
    user.clipboard.quit(thread, &owned)
}

/// 持ち主を壊した知らせ (WM_DRAWCLIPBOARD) が戻った後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct ClipStep {
    /// 知らせ。
    notice: Notice,
    /// 知らせの後に続ける窓の破棄。
    destroying: Box<super::Destruction>,
}

/// 持ち主を壊したクリップボードの変化を知らせ、窓の破棄を続ける。
///
/// # 契約
/// - 拒む: 別のスレッドの見る窓は `Unsupported`。投函の kome の失敗なら `End`
/// - 後: 見る窓が在れば WM_DRAWCLIPBOARD (wParam は持ち主) を送り、戻れば投函へ続ける。無ければすぐに投函する @test(sake::guests clipboard2::the_default_host_matches_windows)
/// - 順序: 送ってから投函する
pub(super) fn announce(ctx: &mut Ctx<'_, '_, User>, notice: Notice, destroying: Box<super::Destruction>) -> Result<Reply, End> {
    let Some(viewer) = notice.viewer else { return disowned(ctx, &notice, destroying) };
    let owner = notice.owner.map(|owner| owner.0).absent(Absent::Unset, 0);
    let window = ctx.dll().window(viewer.0).ok_or(state("クリップボードの窓が無い"))?;
    if window.thread != ctx.thread() {
        return Err(unsupported("CloseClipboard", User32Case::MessageToOtherThreadWindow));
    }
    send(ctx, viewer, WM_DRAWCLIPBOARD, Arg::Value(owner), Arg::Value(0), UserThen::Clipboard(ClipStep { notice, destroying }).then())
}

/// 手続きが戻った後の続き。
pub(super) fn returned(ctx: &mut Ctx<'_, '_, User>, ClipStep { notice, destroying }: ClipStep) -> Result<Reply, End> {
    disowned(ctx, &notice, destroying)
}

/// 知らせる窓へ投函して、持ち主の無くなった中身を整え、窓の破棄を続ける。
fn disowned(ctx: &mut Ctx<'_, '_, User>, notice: &Notice, destroying: Box<super::Destruction>) -> Result<Reply, End> {
    post_updates(ctx, notice)?;
    ctx.dll_mut().clipboard.disowned();
    super::destroy::resume(ctx, destroying)
}

/// 知らせる窓へ WM_CLIPBOARDUPDATE を投函する。
///
/// # 契約
/// - 拒む: 投函の kome の失敗なら `End`
/// - 後: 知らせの窓の順に WM_CLIPBOARDUPDATE を投函する (送る間に壊れた窓は飛ばす) @test(sake::guests clipboard2::the_default_host_matches_windows)
fn post_updates(ctx: &mut Ctx<'_, '_, User>, notice: &Notice) -> Result<(), End> {
    for listener in &notice.listeners {
        let Some(thread) = ctx.dll().window(listener.0).map(|window| window.thread) else { continue };
        let time = TickCount::at(ctx.now());
        let pt = ctx.dll().desktop.cursor;
        let (user, _, env) = ctx.parts();
        super::msg::post(user, env, thread, super::Message { hwnd: listener.0, message: sake_user32_core::clipcalls::WM_CLIPBOARDUPDATE, wparam: u64::from(notice.count), lparam: 0, time, pt })?;
    }
    Ok(())
}
