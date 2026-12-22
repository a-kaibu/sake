//! IsDialogMessageA: 取り出したメッセージがダイアログ (か子) へのものなら配って TRUE。
//!
//! Windows 実機 (guest/bootdlg.golden): ダイアログのクラスでない、ダイアログの欄を持つウィンドウでも同じ。
//! hwnd が NULL のメッセージ (WM_QUIT) は、ダイアログを壊した後でも 0 で、最後のエラーを変えない。

use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::callback::{Arg, Then};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;
use super::super::api::{send, window_or_fail};
use super::super::{Hwnd, WM_TIMER};

/// ダイアログのメッセージの関数。
pub static APIS: [Api; 1] = [
    api!(User32, "IsDialogMessageA", is_dialog_message_a),
];

/// 配る前に IsDialogMessageA が自分で扱うもののあるメッセージ (キーと、マウスのボタン) か。
///
/// # 契約
/// - 後: 0x0100 から 0x0109 のキー、0x00A1 から 0x00AD と 0x0201 から 0x020E のボタンとホイールなら真 @kani(user_dialog_message_input)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
pub(super) const fn handles_input(message: u32) -> bool {
    matches!(message, 0x0100..=0x0109 | 0x00A1..=0x00AD | 0x0201..=0x020E)
}

/// # 契約
/// - 拒む: キーとボタンのメッセージ、手続きのある WM_TIMER、別のスレッドのウィンドウなら `End`
/// - 後: メッセージの宛先が `hwnd` かその子孫なら手続きへ配って TRUE、他は何もせず 0 @test(sake::guests bootdlg::the_default_host_matches_windows)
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
    if handles_input(message.message) {
        return Err(unsupported(API, User32Case::DialogInputMessage));
    }
    if message.message == WM_TIMER && message.lparam != 0 {
        return Err(unsupported(API, User32Case::DialogTimerProc));
    }
    if ctx.dll().window(message.hwnd).is_none_or(|window| window.thread != ctx.at().thread) {
        return Err(unsupported(API, User32Case::MessageToOtherThreadWindow));
    }
    send(ctx, target, message.message, Arg::Value(message.wparam), Arg::Value(message.lparam), Then::Value(TRUE))
}
