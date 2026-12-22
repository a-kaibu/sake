//! メッセージの関数の W 版 (`SendMessageW`・`PostMessageW`・`PostThreadMessageW`・`PeekMessageW`・`GetMessageW`・`DispatchMessageW`)。
//!
//! 全て Windows 実機 (guest/msgwide.golden) で測った: 文字を運ばないメッセージは、ウィンドウのクラスが A 版でも W 版でも同じ値で届く。
//! 互換層の列に入る文字のメッセージは ASCII の WM_CHAR だけで、その値も A 版と W 版で同じ。文字列を運ぶメッセージを文字種の違う
//! ウィンドウへ送ることは [`super::wintext::same_encoding`] が止める。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

use super::msg::{dispatch_message, get_message_a, peek_message_of, post, post_message, send_message};
use super::postable::{PostTo, Posting, posting};
use super::{Encoding, Message, TickCount, User};

/// W 版のメッセージの関数。
pub static APIS: [Api; 7] = [
    api!(User32, "SendMessageW", send_message_w),
    api!(User32, "PostMessageW", post_message_w),
    api!(User32, "PostThreadMessageA", post_thread_message_a),
    api!(User32, "PostThreadMessageW", post_thread_message_w),
    api!(User32, "PeekMessageW", peek_message_w),
    api!(User32, "GetMessageW", get_message_w),
    api!(User32, "DispatchMessageW", dispatch_message_w),
];

/// # 契約
/// - 拒む: [`send_message`] の拒むもの
/// - 後: [`send_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn send_message_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    send_message(ctx, Encoding::Wide, args)
}

/// # 契約
/// - 拒む: [`post_message`] の拒むもの
/// - 後: [`post_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn post_message_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    post_message(ctx, (Encoding::Wide, "PostMessageW"), args)
}

/// # 契約
/// - 拒む: [`post_thread_message`] の拒むもの
/// - 後: [`post_thread_message`] の A 版 @test(sake::guests sendwait::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn post_thread_message_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    post_thread_message(ctx, (Encoding::Ansi, "PostThreadMessageA"), args)
}

/// # 契約
/// - 拒む: [`post_thread_message`] の拒むもの
/// - 後: [`post_thread_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn post_thread_message_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32)) -> Result<Reply, End> {
    post_thread_message(ctx, (Encoding::Wide, "PostThreadMessageW"), args)
}

/// 文字種 `encoding` の、名前 `api` の `PostThreadMessage(スレッドの番号, メッセージ, wParam, lParam)`。
///
/// # 契約
/// - 拒む: [`posting`] の拒むメッセージと積めないとしたメッセージ、呼んだスレッドの他の、列をまだ持たないスレッド (Windows で測っていない) なら `End`
/// - 後: 無いスレッドの番号は ERROR_INVALID_THREAD_ID で FALSE。そうでなければスレッドの列へ、ウィンドウの無いメッセージとして積んで TRUE。最後のエラーは変えない @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積んだ後で合図を送れずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Encoding, &str), (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn post_thread_message(ctx: &mut Ctx<'_, '_, User>, (encoding, api): (Encoding, &'static str), (id, message, wparam, lparam): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let own = ctx.thread();
    let owner = ctx.core().threads.iter().find(|(_, state)| state.id == id).map(|(&thread, _)| thread);
    let Some(owner) = owner else { return ctx.fail(WinError::INVALID_THREAD_ID, FALSE) };
    let wparam = match posting((encoding, ctx.core().code_page), PostTo::Thread, message, wparam, lparam).map_err(|case| unsupported(api, case))? {
        Posting::Queued { wparam } => wparam,
        Posting::Dropped | Posting::Failed(_) => return Err(unsupported(api, User32Case::PostedThreadRefused)),
    };
    if owner != own && !ctx.dll().queues.contains(&owner) {
        return Err(unsupported(api, User32Case::PostToThreadWithoutQueue));
    }
    let time = TickCount::at(ctx.now());
    let pt = ctx.dll().desktop.cursor;
    let (user, _, env) = ctx.parts();
    post(user, env, owner, Message { hwnd: 0, message, wparam, lparam, time, pt })?;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`peek_message_of`] の拒むもの
/// - 後: [`peek_message_of`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn peek_message_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    peek_message_of(ctx, "PeekMessageW", args)
}

/// # 契約
/// - 拒む: [`get_message_a`] の拒むもの
/// - 後: [`get_message_a`] と同じ (列に入る文字は ASCII だけなので、取り出す値も同じ) @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 取り出す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Va, u32, u32, u32)) -> Result<Reply, End>)]
fn get_message_w(ctx: &mut Ctx<'_, '_, User>, (msg, hwnd, first, last): (Va, u32, u32, u32)) -> Result<Reply, End> {
    get_message_a(ctx, (msg.get(), hwnd, first, last))
}

/// # 契約
/// - 拒む: [`dispatch_message`] の拒むもの
/// - 後: [`dispatch_message`] の W 版 @test(sake::guests msgwide::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn dispatch_message_w(ctx: &mut Ctx<'_, '_, User>, (msg,): (u32,)) -> Result<Reply, End> {
    dispatch_message(ctx, Encoding::Wide, msg)
}
