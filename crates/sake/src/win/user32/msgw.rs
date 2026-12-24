//! メッセージの関数の W 版 (`SendMessageW`・`PostMessageW`・`PostThreadMessageW`・`PeekMessageW`・`GetMessageW`・`DispatchMessageW`)。
//!
//! 全て Windows 実機 (guest/msgwide.golden) で測った: 文字を運ばないメッセージは、ウィンドウのクラスが A 版でも W 版でも同じ値で届く。
//! 互換層の列に入る文字のメッセージは ASCII の WM_CHAR だけで、その値も A 版と W 版で同じ。文字列を運ぶメッセージを文字種の違う
//! ウィンドウへ送ることは [`super::wintext::same_encoding`] が止める。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::args::{Flags, Lparam, MessageNumber, ThreadNumber, Wparam};
use crate::win::ctx::Ctx;

use crate::win::user32::Hwnd;
use super::msg::{dispatch_message, get_message_a, peek_message_of, post_message, post_thread_message, send_message};
use super::{Encoding, User};

/// W 版のメッセージの関数。
pub static APIS: [Api; 6] = [
    api!(User32, "SendMessageW", typed send_message_w),
    api!(User32, "PostMessageW", typed post_message_w),
    api!(User32, "PostThreadMessageW", typed post_thread_message_w),
    api!(User32, "PeekMessageW", typed peek_message_w),
    api!(User32, "GetMessageW", typed get_message_w),
    api!(User32, "DispatchMessageW", typed dispatch_message_w),
];

/// # 契約
/// - 拒む: [`send_message`] の拒むもの
/// - 後: [`send_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn send_message_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    send_message(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`post_message`] の拒むもの
/// - 後: [`post_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn post_message_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    post_message(ctx, (Encoding::Wide, "PostMessageW"), args)
}

/// `PostThreadMessageW(スレッドの番号, メッセージ, wParam, lParam)`。
///
/// # 契約
/// - 拒む: [`post_thread_message`] の拒むもの
/// - 後: [`post_thread_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows) @test(sake::guests queuestat::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
fn post_thread_message_w(ctx: &mut Ctx<'_, '_, User>, args: (ThreadNumber, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    post_thread_message(ctx, (Encoding::Wide, "PostThreadMessageW"), args)
}

/// # 契約
/// - 拒む: [`peek_message_of`] の拒むもの
/// - 後: [`peek_message_of`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End>)]
fn peek_message_w(ctx: &mut Ctx<'_, '_, User>, args: (Va, Hwnd, MessageNumber, MessageNumber, Flags)) -> Result<Reply, End> {
    peek_message_of(ctx, "PeekMessageW", args)
}

/// # 契約
/// - 拒む: [`get_message_a`] の拒むもの
/// - 後: [`get_message_a`] と同じ (列に入る文字は ASCII だけなので、取り出す値も同じ) @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End>)]
fn get_message_w(ctx: &mut Ctx<'_, '_, User>, (msg, hwnd, first, last): (Va, Hwnd, MessageNumber, MessageNumber)) -> Result<Reply, End> {
    get_message_a(ctx, (msg, hwnd, first, last))
}

/// # 契約
/// - 拒む: [`dispatch_message`] の拒むもの
/// - 後: [`dispatch_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va,)) -> Result<Reply, End>)]
fn dispatch_message_w(ctx: &mut Ctx<'_, '_, User>, (msg,): (Va,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Wide, msg.get())
}
