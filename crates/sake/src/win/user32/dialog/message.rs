//! IsDialogMessageA: 取り出したメッセージがダイアログ (か子) へのものなら配って TRUE。
//!
//! Windows 実機 (guest/bootdlg.golden): ダイアログのクラスでない、ダイアログの欄を持つウィンドウでも同じ。
//! キーと左のボタンは [`navigate`] が扱う。hwnd が NULL のメッセージ (WM_QUIT) は、ダイアログを壊した後でも 0 で、最後のエラーを変えない。

use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;
use super::super::api::{send, window_or_fail};
use super::super::{Hwnd, WM_TIMER};
use super::navigate;

/// ダイアログのメッセージの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "IsDialogMessageA", is_dialog_message_a),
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
/// - 後: 0x0201 は [`Route::Click`]、0x0100 は [`Route::Key`]、0x0102 は [`Route::Char`]、0x0101・0x0202・0x0203 と入力でないものは [`Route::Dispatch`]、他のキー (0x0109 まで) とボタンとホイール (0x00A1 から 0x00AD、0x020E まで) は [`Route::Unmeasured`] @kani(user_dialog_message_input)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> Route)]
pub(super) const fn route(message: u32) -> Route {
    match message {
        0x0201 => Route::Click,
        0x0100 => Route::Key,
        0x0102 => Route::Char,
        0x0101 | 0x0202 | 0x0203 => Route::Dispatch,
        0x0103..=0x0109 | 0x00A1..=0x00AD | 0x0204..=0x020E => Route::Unmeasured,
        _ => Route::Dispatch,
    }
}

/// # 契約
/// - 拒む: 測っていない入力のメッセージ、[`navigate`] の拒むもの、手続きのある WM_TIMER、別のスレッドのウィンドウなら `End`
/// - 後: メッセージの宛先が `hwnd` かその子孫なら、押したキーと左のボタンは [`navigate`] の扱いをし、ボタンへのスペースの文字は捨て、他は手続きへ配って TRUE。宛先が他なら何もせず 0 @test(sake::guests bootdlg::the_default_host_matches_windows) @test(sake::guests dlgspy::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn is_dialog_message_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, msg): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "IsDialogMessageA";
    let message = match super::super::msg::read_msg(ctx, msg)? {
        Ok(message) => message,
        Err(reply) => return Ok(reply),
    };
    if message.hwnd == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if let Err(reply) = window_or_fail(ctx, hwnd, FALSE)? {
        return Ok(reply);
    }
    let target = Hwnd(message.hwnd);
    if message.hwnd != hwnd && !super::super::family::descendants(ctx.dll(), Hwnd(hwnd)).contains(&target) {
        return Ok(Reply::Return(FALSE));
    }
    if message.message == WM_TIMER && message.lparam != 0 {
        return Err(unsupported(API, User32Case::DialogTimerProc));
    }
    if ctx.dll().window(message.hwnd).is_none_or(|window| window.thread != ctx.at().thread) {
        return Err(unsupported(API, User32Case::MessageToOtherThreadWindow));
    }
    match route(message.message) {
        Route::Unmeasured => return Err(unsupported(API, User32Case::DialogInputMessage)),
        Route::Key => return navigate::pressed(ctx, Hwnd(hwnd), message, msg),
        Route::Char => return navigate::typed(ctx, message, msg),
        Route::Click if message.hwnd != hwnd => return navigate::clicked(ctx, Hwnd(hwnd), message),
        Route::Click | Route::Dispatch => {}
    }
    send(ctx, target, message.message, Arg::Value(message.wparam), Arg::Value(message.lparam), Then::Value(TRUE))
}
