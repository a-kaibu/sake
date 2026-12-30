//! メッセージの関数の W 版 (`SendMessageW`・`PostMessageW`・`PostThreadMessageW`・`PeekMessageW`・`GetMessageW`・`DispatchMessageW`)。
//!
//! 全て Windows 実機 (guest/msgwide.golden) で測った: 文字を運ばないメッセージは、ウィンドウのクラスが A 版でも W 版でも同じ値で届く。
//! 互換層の列に入る文字のメッセージは ASCII の WM_CHAR だけで、その値も A 版と W 版で同じ。文字列を運ぶメッセージを文字種の違う
//! ウィンドウへ送ることは [`super::wintext::same_encoding`] が止める。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::Api;
use sake::win::args::{Flags, MessageNumber};
use sake::win::ctx::Ctx;
use sake::win::portable::MsgAt;

use sake::win::args::Hwnd;
use sake_user32_core::posting::{PostMessage, PostThreadMessage};
use super::msg::{dispatch_message, get_message_a, peek_message_of, sending};
use super::{Encoding, User};

/// W 版のメッセージの関数。
pub static APIS: [Api; 6] = [
    row!(User32, "SendMessageW", step(sending) sake_user32_core::sending::calls::SendMessageW, crate::frame::FirstUse::SIZED),
    row!(User32, "PostMessageW", step(crate::msg::queued::postal) PostMessage<true, crate::seq::Step>),
    row!(User32, "PostThreadMessageW", narrow step(crate::msg::queued::postal) PostThreadMessage<true, crate::seq::Step>, crate::frame::FirstUse::UNMEASURED),
    row!(User32, "PeekMessageW", portable peek_message_w),
    row!(User32, "GetMessageW", portable get_message_w),
    row!(User32, "DispatchMessageW", portable dispatch_message_w),
];

/// # 契約
/// - 拒む: [`peek_message_of`] の拒むもの
/// - 後: [`peek_message_of`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (MsgAt, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End>)]
fn peek_message_w(ctx: &mut Ctx<'_, '_, User>, args: (MsgAt, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End> {
    peek_message_of(ctx, "PeekMessageW", args)
}

/// # 契約
/// - 拒む: [`get_message_a`] の拒むもの
/// - 後: [`get_message_a`] と同じ (列に入る文字は ASCII だけなので、取り出す値も同じ) @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (MsgAt, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End>)]
fn get_message_w(ctx: &mut Ctx<'_, '_, User>, (msg, hwnd, first, last): (MsgAt, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End> {
    get_message_a(ctx, (msg, hwnd, first, last))
}

/// # 契約
/// - 拒む: [`dispatch_message`] の拒むもの
/// - 後: [`dispatch_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (MsgAt,)) -> Result<Reply, End>)]
fn dispatch_message_w(ctx: &mut Ctx<'_, '_, User>, (msg,): (MsgAt,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Wide, msg)
}
