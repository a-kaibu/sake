//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

use kome::{Interruptible, WaitMode, WaitStart};
use crate::pipe::named::read;
use crate::pipe::names::{Waited, waited};
use sake::guest::Va;
use sake::win::args::Millis;
use sake::end::{End, or_limit};
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use crate::folders::Chars;
use sake::win::kernel32::park::signal_of;
use sake::win::kernel32::wait::deadline_after;
use sake::win::{Pending, Reply, state};
use sake::win::kernel32::pipe::waits::{Waiter, woken};

/// 関数の表。
pub static APIS: [Api; 2] = [api!(Kernel32, "WaitNamedPipeA", wait_named_pipe_a), api!(Kernel32, "WaitNamedPipeW", wait_named_pipe_w)];

/// ERROR_BAD_PATHNAME: パイプの下の名前でない。
const BAD_PATHNAME: WinError = WinError::code::<161>();

/// `WaitNamedPipeA(名前, 待つミリ秒)`。
///
/// # 契約
/// - 拒む: [`wait_named_pipe`] の拒むもの
/// - 後: [`wait_named_pipe`] と同じ (名前は既定の ANSI コードページ) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait_named_pipe`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Millis)) -> Result<Reply, End>)]
fn wait_named_pipe_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Millis)) -> Result<Reply, End> {
    wait_named_pipe(ctx, "WaitNamedPipeA", Chars::Ansi, args)
}

/// `WaitNamedPipeW(名前, 待つミリ秒)`。
///
/// # 契約
/// - 拒む: [`wait_named_pipe`] の拒むもの
/// - 後: [`wait_named_pipe`] と同じ (名前は UTF-16) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait_named_pipe`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Millis)) -> Result<Reply, End>)]
fn wait_named_pipe_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Millis)) -> Result<Reply, End> {
    wait_named_pipe(ctx, "WaitNamedPipeW", Chars::Wide, args)
}

/// A 版か W 版の WaitNamedPipe。
///
/// # 契約
/// - 拒む: NULL の名前と、[`read`] の拒む名前は `Unsupported`。待ちを始められなければ `End`
/// - 後: 空きがあれば TRUE (最後のエラーは変えない)。無ければ `millis` ミリ秒 (0 なら最初のパイプの決めた時間、INFINITE ならいつまでも) まで待ち、空けば TRUE、時間が過ぎれば ERROR_SEM_TIMEOUT、名前が無いか無くなれば ERROR_FILE_NOT_FOUND で FALSE。`\\.\pipe\` と `\\localhost\pipe\` は ERROR_INVALID_PARAMETER、パイプの下でない名前は ERROR_BAD_PATHNAME で FALSE @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 待ちを始めた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, Millis)) -> Result<Reply, End>)]
fn wait_named_pipe(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, millis): (Va, Millis)) -> Result<Reply, End> {
    let units = match read(ctx, api, name, chars)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    let name = match waited(&units) {
        Waited::Pipe(name) => name,
        Waited::Nameless => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Waited::Elsewhere => return ctx.fail(BAD_PATHNAME, FALSE),
    };
    match ctx.dll().pipes.vacancy(&name) {
        Some(Ok(())) => return Ok(Reply::Return(TRUE)),
        Some(Err(error)) => return ctx.fail(error, FALSE),
        None => {}
    }
    let millis = if millis.0 == 0 { ctx.dll().pipes.patience(&name).ok_or(state("待つ名前のパイプが無い"))? } else { millis.0 };
    let (thread, process) = (ctx.thread(), ctx.process());
    let deadline = deadline_after(&ctx.core().periods, ctx.now(), millis);
    let signal = signal_of(ctx, thread)?;
    ctx.dll_mut().pipes.waiters.asleep.insert(thread, Waiter { process, signal, name });
    match or_limit(ctx.env().kernel.wait(thread, &[signal], WaitMode::Any, deadline, Interruptible::No))? {
        Ok(WaitStart::Blocked) => Ok(Reply::Block(Pending::PipeName)),
        Ok(WaitStart::Done(outcome)) => woken(ctx, outcome),
        Err(resource) => Err(End::Limit(resource)),
    }
}
