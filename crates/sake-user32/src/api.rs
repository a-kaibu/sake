//! user32 の関数の表と、クラス・ウィンドウの関数。メッセージとタイマの関数は [`super::msg`]。

use sake_winapi::args::{Ansi, Wide};
use sake::win::step::MessageAnswer;
use sake_num::Clamped;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake::win::abi::{self, Guest};
use super::class::{class_info, registering};
use sake_user32_core::classes::query::GetClassInfoWide;
use sake_user32_core::classes::query::ansi::{GetClassInfoAnsi, GetClassInfoExAnsi};
use super::group::set_active_window;
use super::create::{create_window_ex_a, create_window_ex_w};
use super::defproc::{def_window_proc_row_a, def_window_proc_row_w};
use super::input::send::send_input;
use super::input::api::show_window;
use sake_user32_core::translating::TranslateMessage;
use super::input::focus::keyboard;
use crate::input::api::asked as inputask;
use sake_user32_core::inputask as ask;
use super::input::cursor::set_cursor_pos;
use super::timers::timing;
use super::imewnd::Known;
use super::seq::Step;
use sake_user32_core::timers::calls::{kill_timer, set_timer};
use sake_user32_core::callproc::{CallWindowProcA, CallWindowProcW};
use super::msg::{sending, dispatch_message_a};
use super::{Hwnd, Window};
use sake::end::End;
use sake::win::callback::Args;
use sake::guest::Va;
use sake::win::api::{Api, At, TRUE, unsupported};
use sake_user32_core::unregister::unregister_class;
use sake_gdi32::{draw_focus_rect, fill_rect, frame_rect, invert_rect};
use sake::win::callback::{Arg, Callback, Then};
use sake::win::{Env, Reply, state};
use kome::ProcessId;

/// 実装している user32 の関数。
pub static APIS: [Api; 61] = [
    row!(User32, "RegisterClassA", step(registering) sake_user32_core::classes::register::RegisterClass<Ansi, false>, crate::frame::FirstUse::BOTH),
    row!(User32, "RegisterClassExA", step(registering) sake_user32_core::classes::register::RegisterClass<Ansi, true>, crate::frame::FirstUse::CALLED),
    row!(User32, "UnregisterClassA", pure(unregistering) unregister_class::<Ansi>),
    row!(User32, "UnregisterClassW", pure(unregistering) unregister_class::<Wide>),
    row!(User32, "GetClassInfoA", narrow step(class_info) GetClassInfoAnsi, crate::frame::FirstUse::CALLED),
    row!(User32, "CreateWindowExA", portable create_window_ex_a, crate::frame::FirstUse::CALLED),
    row!(User32, "CreateWindowExW", portable create_window_ex_w, crate::frame::FirstUse::BOTH),
    row!(User32, "DestroyWindow", portable destroy_window),
    row!(User32, "DefWindowProcA", portable def_window_proc_row_a),
    row!(User32, "DefWindowProcW", portable def_window_proc_row_w, crate::frame::FirstUse::SIZED),
    row!(User32, "SendMessageA", step(sending) sake_user32_core::sending::calls::SendMessageA),
    row!(User32, "SendNotifyMessageA", narrow step(super::msg::sending) sake_user32_core::sending::notices::SendNotifyMessage<Ansi>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SendNotifyMessageW", narrow step(super::msg::sending) sake_user32_core::sending::notices::SendNotifyMessage<Wide>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SendMessageTimeoutA", narrow step(super::msg::timing) sake_user32_core::sending::timeout::SendMessageTimeout<Ansi>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SendMessageTimeoutW", narrow step(super::msg::timing) sake_user32_core::sending::timeout::SendMessageTimeout<Wide>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "CallWindowProcW", narrow step(crate::longs::calling) CallWindowProcW, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "RegisterClassW", step(registering) sake_user32_core::classes::register::RegisterClass<Wide, false>, crate::frame::FirstUse::BOTH),
    row!(User32, "GetClassInfoW", narrow step(class_info) GetClassInfoWide<false>, crate::frame::FirstUse::CALLED),
    row!(User32, "CallWindowProcA", narrow step(crate::longs::calling) CallWindowProcA, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "PostMessageA", step(crate::msg::queued::postal) sake_user32_core::posting::PostMessage<Ansi, crate::seq::Step>),
    row!(User32, "PostThreadMessageA", narrow step(crate::msg::queued::postal) sake_user32_core::posting::PostThreadMessage<Ansi, crate::seq::Step>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetMessageA", step(super::msg::looking) sake_user32_core::retrieving::GetMessage),
    row!(User32, "DispatchMessageA", portable dispatch_message_a),
    row!(User32, "PostQuitMessage", step(crate::msg::queued::queuing) sake_user32_core::queued::PostQuitMessage<crate::seq::Step>),
    row!(User32, "SetTimer", address_answer pure(timing) set_timer::<Step, Known<'_>>),
    row!(User32, "KillTimer", pure(timing) kill_timer::<Step, Known<'_>>),
    row!(User32, "FillRect", portable fill_rect, crate::frame::FirstUse::CALLED),
    row!(User32, "FrameRect", portable frame_rect),
    row!(User32, "InvertRect", invert_rect),
    row!(User32, "DrawFocusRect", portable draw_focus_rect),
    row!(User32, "ShowOwnedPopups", step(crate::family::owned::popups) crate::family::owned::ShowOwnedPopups),
    row!(User32, "ShowWindow", portable show_window),
    row!(User32, "ShowWindowAsync", step(super::input::posting::posting) sake_user32_core::showasync::ShowWindowAsync),
    row!(User32, "SetForegroundWindow", step(crate::input::foreground::fronting) sake_user32_core::setforeground::SetForegroundWindow),
    row!(User32, "GetForegroundWindow", pure(inputask::foreground) ask::get_foreground_window),
    row!(User32, "SetActiveWindow", set_active_window),
    row!(User32, "SetFocus", step(crate::input::focus::focusing) sake_user32_core::setfocus::SetFocus),
    row!(User32, "GetFocus", pure(keyboard) sake_user32_core::focus::get_focus),
    row!(User32, "GetActiveWindow", pure(inputask::active) ask::get_active_window),
    row!(User32, "SetCursorPos", set_cursor_pos, crate::frame::FirstUse::CALLED),
    row!(User32, "ClipCursor", narrow pure(crate::desktop::nothing) sake_user32_core::cursorcalls::clip_cursor, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetCursorPos", pure(inputask::cursor) ask::get_cursor_pos),
    row!(User32, "GetCursorInfo", narrow pure(super::input::cursor::info) sake_user32_core::cursorcalls::get_cursor_info, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "SendInput", send_input, crate::frame::FirstUse::CALLED),
    row!(User32, "GetKeyState", pure(inputask::key_state) ask::get_key_state),
    row!(User32, "GetAsyncKeyState", narrow pure(inputask::async_keys) ask::get_async_key_state, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "TranslateMessage", step(crate::msg::queued::translating) TranslateMessage<crate::seq::Step>),
    row!(User32, "WindowFromDC", step(super::paint::dc_lookup) sake_user32_core::dcwindow::WindowFromDc),
    row!(User32, "GetDC", step(super::paint::framing) sake_user32_core::windowdc::GetDc, crate::frame::FirstUse::BOTH),
    row!(User32, "GetDCEx", step(crate::paint::dcex::cutting) sake_user32_core::getdcex::GetDcEx, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "ReleaseDC", step(super::paint::releasing) sake_user32_core::releasedc::ReleaseDc, crate::frame::FirstUse::BOTH),
    row!(User32, "GetWindowDC", step(super::paint::framing) sake_user32_core::windowdc::GetWindowDc, crate::frame::FirstUse::BOTH),
    row!(User32, "BeginPaint", step(super::paint::beginning) sake_user32_core::beginpaint::BeginPaint),
    row!(User32, "EndPaint", step(super::paint::ending) sake_user32_core::endpaint::EndPaint),
    row!(User32, "InvalidateRect", pure(super::paint::update_view) sake_user32_core::invalidate::invalidate_rect, crate::frame::FirstUse::SIZED),
    row!(User32, "RedrawWindow", pure(super::paint::update_view) sake_user32_core::invalidate::redraw_window),
    row!(User32, "GetUpdateRect", pure(super::paint::update_view) sake_user32_core::invalidate::get_update_rect, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "UpdateWindow", step(super::paint::updating) sake_user32_core::updatewindow::UpdateWindow),
    row!(User32, "RegisterClassExW", step(registering) sake_user32_core::classes::register::RegisterClass<Wide, true>, crate::frame::FirstUse::BOTH),
    row!(User32, "GetClassInfoExA", narrow step(class_info) GetClassInfoExAnsi, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "GetClassInfoExW", narrow step(class_info) GetClassInfoWide<true>, crate::frame::FirstUse::UNMEASURED),
];

/// WM_NULL。
pub use sake_user32_core::wm::WM_NULL;
/// WM_CREATE。
pub use sake_user32_core::wm::WM_CREATE;
/// WM_DESTROY。
pub use sake_user32_core::wm::WM_DESTROY;
/// WM_MOVE。
pub use sake_user32_core::wm::WM_MOVE;
/// WM_SIZE。
pub use sake_user32_core::wm::WM_SIZE;
/// WM_CLOSE。
pub use sake_user32_core::wm::WM_CLOSE;
/// WM_NCCREATE。
pub use sake_user32_core::wm::WM_NCCREATE;
/// WM_NCDESTROY。
pub use sake_user32_core::wm::WM_NCDESTROY;
/// WM_NCCALCSIZE。
pub use sake_user32_core::wm::WM_NCCALCSIZE;
/// WM_GETMINMAXINFO。
pub use sake_user32_core::wm::WM_GETMINMAXINFO;
/// WM_UAHDESTROYWINDOW (文書に無い番号。Windows 実機は DestroyWindow の最初に送る)。
pub use sake_user32_core::wm::WM_UAHDESTROYWINDOW;
/// WM_USER。
pub use sake_user32_core::wm::WM_USER;

/// WS_VISIBLE。
pub const WS_VISIBLE: u32 = 0x1000_0000;
/// SIZE_RESTORED。
pub(super) const SIZE_RESTORED: u32 = 0;
/// 名前の長さの上限 (クラスの名前と題名)。
pub(super) const NAME_LIMIT: usize = 256;
pub(super) use sake_user32_core::findwindow::SYSTEM_CLASSES;

/// ゲストの名前 (C の文字列)。HIWORD が 0 ならアトムとして `Err(atom)`。
#[flux_rs::spec(fn(ProcessId, &mut Env, At, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(crate) fn guest_name(process: ProcessId, env: &mut Env<'_>, at: At, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    if sake_user32_core::control::calc::high_word(addr) == 0 {
        return Ok(Ok(Err(u16::clamped(addr))));
    }
    Ok(abi::read_name(process, env, Va::new(addr), NAME_LIMIT.saturating_sub(1), unsupported(api, User32Case::NameOver256Bytes)).or_raise(at)?.map(Ok))
}

/// 文脈のスレッドから読む [`guest_name`]。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End>)]
pub(super) fn name(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Result<Vec<u8>, u16>, Reply>, End> {
    let at = ctx.at();
    guest_name(ctx.process(), ctx.env(), at, api, addr)
}

/// `hwnd` のウィンドウ。無ければ ERROR_INVALID_WINDOW_HANDLE で `value` を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, u32, u32) -> Result<Result<&Window, Reply>, End>)]
pub(super) fn window_or_fail<'w>(ctx: &'w mut Ctx<'_, '_, User>, hwnd: u32, value: u32) -> Result<Result<&'w Window, Reply>, End> {
    if ctx.dll().window(hwnd).is_none() {
        return Ok(Err(super::imewnd::missing(ctx, hwnd, crate::imewnd::Answer(value))?));
    }
    ctx.dll().window(hwnd).map(Ok).ok_or(state("確かめたウィンドウが無い"))
}

/// 呼んだスレッドのウィンドウ `hwnd` か確かめる。無ければ ERROR_INVALID_WINDOW_HANDLE で 0 を返す答え。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<(), Reply>, End>)]
pub(super) fn own_window_or_fail(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: u32) -> Result<Result<(), Reply>, End> {
    let thread = ctx.thread();
    match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) if window.thread != thread => Err(unsupported(api, User32Case::OtherThreadsWindow)),
        Ok(_) => Ok(Ok(())),
        Err(reply) => Ok(Err(reply)),
    }
}

/// ウィンドウの手続きを呼ぶ。手続きは呼ぶ時点のもの (作成の途中で取り替えられていてもよい)。
pub(super) fn send(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let target = ctx.dll().window(hwnd.0).ok_or(state("送り先のウィンドウが無い"))?.proc_addr;
    Ok(sent(ctx, target, (hwnd, message, wparam, lparam), then))
}

/// 手続き `target` へメッセージを送る呼び出し。送るメッセージを見るフックがあれば先に見せる。送るメッセージは全てここを通る。
pub(super) fn sent(ctx: &mut Ctx<'_, '_, User>, target: u32, (hwnd, message, wparam, lparam): (Hwnd, u32, Arg, Arg), then: Then) -> Reply {
    let then = super::hook::watched(ctx, then);
    Reply::Call(Callback { target, args: procedure_args(hwnd, message, wparam, lparam), then })
}

/// ウィンドウの手続きを直接呼ぶ (投函したメッセージの配達)。送るメッセージではないので、フックには見せない。
pub(super) fn deliver(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg, then: Then) -> Result<Reply, End> {
    let target = ctx.dll().window(hwnd.0).ok_or(state("届け先のウィンドウが無い"))?.proc_addr;
    Ok(Reply::Call(Callback { target, args: procedure_args(hwnd, message, wparam, lparam), then }))
}

/// ウィンドウの手続きの引数。LPARAM は符号つきの番地の幅の値なので、語で渡すなら [`Arg::Signed`] にする。送る呼び出し ([`sent`]) の他は、
/// 投函したメッセージの配達、CallWindowProc、ダイアログの手続きの直接の呼び出しが使う。
pub(super) fn procedure_args(hwnd: Hwnd, message: u32, wparam: Arg, lparam: Arg) -> Args {
    let lparam = match lparam {
        Arg::Value(value) => Arg::Signed(value),
        other @ (Arg::Pointer(_) | Arg::Double(_) | Arg::Block(_) | Arg::Record(_) | Arg::Linked { .. } | Arg::Frame(_) | Arg::Cleared { .. } | Arg::Signed(_) | Arg::Exact(_) | Arg::Shaped { .. }) => other,
    };
    match (&wparam, &lparam) {
        (&Arg::Value(wparam), &Arg::Signed(lparam)) if !super::theme::rewritten(message) => Args::Window([hwnd.0, message, wparam, lparam]),
        _ => Args::Listed(super::theme::widened(message, vec![Arg::Value(hwnd.0), Arg::Value(message), wparam, lparam])),
    }
}

/// モジュール `instance` に登録した名前 `key` (大文字にした名前) のゲストのクラスのアトム。
///
/// # 契約
/// - 拒む: 当たるゲストのクラスが無く、riched32 が登録した同じ名前の全体のクラスが在れば (全体のクラスを引く使い方は測っていない) `Unsupported`
/// - 後: 当たるゲストのクラスのアトム、無ければ `None` @test(sake::guests richedit::the_default_host_matches_windows)
pub(crate) fn module_class(ctx: &Ctx<'_, '_, User>, api: &'static str, key: &[u8], instance: u32) -> Result<Option<u16>, End> {
    let found = ctx.dll().find_class(key, instance);
    if found.is_none() && super::richedit::present(ctx, key).is_some() {
        return Err(unsupported(api, User32Case::GlobalClassLookup));
    }
    Ok(found)
}

/// 壊し始め、壊し終えたら TRUE を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd,)) -> Result<Reply, End>)]
fn destroy_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (Hwnd,)) -> Result<Reply, End> {
    super::destroy::begin_destroy(ctx, hwnd.0, MessageAnswer::short(TRUE))
}

/// クラスを消す関数の借りる状態。
fn unregistering<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> sake_user32_core::unregister::View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let User { local, dcs, .. } = user;
    sake_user32_core::unregister::View { classes: &mut local.classes, extras: &mut local.class_bytes, dcs, guest: sake::win::step::Guest::new(env, process) }
}
