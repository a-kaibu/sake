//! IsDialogMessageA: 取り出したメッセージがダイアログ (か子) へのものなら配って TRUE。
//!
//! Windows 実機 (guest/bootdlg.golden): ダイアログのクラスでない、ダイアログの欄を持つウィンドウでも同じ。
//! キーと左のボタンは [`navigate`] が扱う。hwnd が NULL のメッセージ (WM_QUIT) は、ダイアログを壊した後でも 0 で、最後のエラーを変えない。

use crate::seq::Words;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::callback::{Arg, Then};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::portable::MsgAt;
use crate::User;
use crate::Encoding;
use sake::win::Reply;
use super::super::api::send;
use super::super::{Hwnd, WM_TIMER};
use super::navigate;

/// ダイアログのメッセージの関数。
pub static APIS: [Api; 2] = [
    row!(User32, "IsDialogMessageA", is_dialog_message_a),
    row!(User32, "IsDialogMessageW", is_dialog_message_w),
];

/// IsDialogMessageA の、メッセージの番号ごとの扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// 手続きへ配る。
    Dispatch,
    /// 押した左のボタン ([`navigate::clicked`])。
    Click,
    /// 押したキー ([`navigate::pressed`])。
    Key,
    /// 文字。
    Char,
    /// 測っていない入力。
    Unmeasured,
}

/// メッセージ `message` の扱い。
///
/// # 契約
/// - 後: 0x0201 は [`Route::Click`]、0x0100 は [`Route::Key`]、0x0102 は [`Route::Char`]、0x0101・0x0202・0x0203 とクライアントの外の左のボタンと動き (guest/dlgnc.golden) と入力でないものは [`Route::Dispatch`]、他のキー (0x0109 まで) とボタンとホイール (0x00A4 から 0x00AD、0x020E まで) は [`Route::Unmeasured`] @kani(user_dialog_message_input)
#[must_use]
pub(super) const fn route(message: u32) -> Route {
    match message {
        0x0201 => Route::Click,
        0x0100 => Route::Key,
        0x0102 => Route::Char,
        0x0103..=0x0109 | 0x00A4..=0x00AD | 0x0204..=0x020E => Route::Unmeasured,
        _ => Route::Dispatch,
    }
}

/// `IsDialogMessageA(hwnd, msg)`。
///
/// # 契約
/// - 後: [`is_dialog_message`] の Ansi の呼び出し @test(sake::guests dlgmsgw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn is_dialog_message_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va)) -> Result<Reply, End> {
    is_dialog_message(ctx, Encoding::Ansi, args)
}

/// `IsDialogMessageW(hwnd, msg)`。
///
/// # 契約
/// - 後: [`is_dialog_message`] の Wide の呼び出し @test(sake::guests dlgmsgw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Va)) -> Result<Reply, End>)]
fn is_dialog_message_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Va)) -> Result<Reply, End> {
    is_dialog_message(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 拒む: 測っていない入力のメッセージ、[`navigate`] の拒むもの、手続きのある WM_TIMER、別のスレッドのウィンドウなら `End`
/// - 後: メッセージの宛先が `hwnd` かその子孫なら、押したキーと左のボタンは [`navigate`] の扱いをし、ボタンへのスペースの文字は捨て、他は手続きへ配って TRUE。宛先が他なら何もせず 0 @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Encoding, (Hwnd, Va)) -> Result<Reply, End>)]
fn is_dialog_message(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, (hwnd, msg): (Hwnd, Va)) -> Result<Reply, End> {
    let api = encoding.pick("IsDialogMessageA", "IsDialogMessageW");
    let message = match super::super::msg::read_msg(ctx, MsgAt::narrow(msg))? {
        Ok(message) => message,
        Err(reply) => return Ok(reply),
    };
    if message.hwnd == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 無いダイアログは 0 で、最後のエラーを変えない (guest/dlgmsgw.golden)。
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let target = Hwnd(message.hwnd);
    if message.hwnd != hwnd.0 && !ctx.dll().windows.descendants(hwnd).contains(&target) {
        return Ok(Reply::Return(FALSE));
    }
    if message.message == WM_TIMER && message.lparam != 0 {
        return Err(unsupported(api, User32Case::DialogTimerProc));
    }
    if ctx.dll().window(message.hwnd).is_none_or(|window| window.thread != ctx.at().thread) {
        return Err(unsupported(api, User32Case::MessageToOtherThreadWindow));
    }
    match route(message.message) {
        Route::Unmeasured => return Err(unsupported(api, User32Case::DialogInputMessage)),
        Route::Key => return navigate::pressed(ctx, hwnd, message, msg.get()),
        Route::Char => return navigate::typed(ctx, hwnd, message, msg.get()),
        Route::Click if message.hwnd != hwnd.0 => return navigate::clicked(ctx, hwnd, message),
        Route::Click | Route::Dispatch => {}
    }
    let Words { wparam, lparam, .. } = crate::message::words(api, message)?;
    // キャレットの点滅は DispatchMessageA と同じく手続きへ送らない。
    if crate::control::caret::blinks(message.message, wparam, lparam) {
        crate::control::caret::blink(ctx, target)?;
        return Ok(Reply::Return(TRUE));
    }
    super::super::wintext::same_encoding(ctx, api, encoding, target, (sake::win::args::MessageNumber(message.message), sake::win::portable::MessageWparam(u64::from(wparam))))?;
    send(ctx, target, message.message, Arg::Value(wparam), Arg::Value(lparam), Then::Value(TRUE))
}
