//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

use sake_save::Save;
use std::collections::BTreeMap;

use kome::{Interruptible, ObjectId, ProcessId, SignalOp, ThreadId, WaitMode, WaitOutcome, WaitStart};

use super::Pipes;
use super::link::Stage;
use super::named::{placed, read};
use super::names::Place;
use crate::guest::Va;
use crate::win::args::Millis;
use crate::end::{End, or_limit};
use crate::host::FoldedPath;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::park::signal_of;
use crate::win::kernel32::wait::deadline_after;
use crate::win::{Pending, Reply, state};

/// 関数の表。
pub static APIS: [Api; 2] = [api!(Kernel32, "WaitNamedPipeA", wait_named_pipe_a), api!(Kernel32, "WaitNamedPipeW", wait_named_pipe_w)];

/// ERROR_SEM_TIMEOUT: 時間のうちに空かなかった。
const SEM_TIMEOUT: WinError = WinError::code::<121>();
/// ERROR_BAD_PATHNAME: パイプの下の名前でない。
const BAD_PATHNAME: WinError = WinError::code::<161>();

/// 空きを待つスレッドと、起こしたスレッドの答え (システム全体)。
#[derive(Debug, Default, Save)]
pub(super) struct Waiters {
    /// 待っているスレッド。
    #[save(1)]
    asleep: BTreeMap<ThreadId, Waiter>,
    /// 起こしたスレッドが受け取る答え (空いたら `Ok`)。
    #[save(2)]
    told: BTreeMap<ThreadId, Result<(), WinError>>,
}

/// 名前の空きを待つスレッド。
#[derive(Debug, Save)]
struct Waiter {
    #[save(1)]
    process: ProcessId,
    #[save(2)]
    signal: ObjectId,
    #[save(3)]
    name: FoldedPath,
}

impl Waiters {
    /// 待っているスレッドが無いか。
    ///
    /// # 契約
    /// - 後: 待っているスレッドが無いか @test(sake::guests npopen::the_default_host_matches_windows)
    pub(super) fn is_empty(&self) -> bool {
        self.asleep.is_empty()
    }

    /// 終わったスレッドの待ちと答えを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` の待ちも答えも残らない @test(sake::guests npopen::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn forget(&mut self, thread: ThreadId) {
        self.asleep.remove(&thread);
        self.told.remove(&thread);
    }
}

/// 段階の並び `stages` の空き (名前の違うパイプと、サーバーの端が閉じたパイプは `None`)。
///
/// # 契約
/// - 拒む: 名前のパイプがあっても空きが無ければ `None`
/// - 後: 相手を待っている段階があれば `Ok`、一つも段階が無ければ ERROR_FILE_NOT_FOUND @kani(pipe_vacancy)
fn judged(stages: impl Iterator<Item = Option<Stage>>) -> Option<Result<(), WinError>> {
    let mut served = false;
    for stage in stages.flatten() {
        if stage == Stage::Listening {
            return Some(Ok(()));
        }
        served = true;
    }
    if served { None } else { Some(Err(WinError::FILE_NOT_FOUND)) }
}

impl Pipes {
    /// `name` の名前の空き。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `None`
    /// - 後: 相手を待っているパイプがあれば `Ok`、サーバーの端の開いているパイプが無ければ ERROR_FILE_NOT_FOUND @test(sake::guests npopen::the_default_host_matches_windows)
    fn vacancy(&self, name: &FoldedPath) -> Option<Result<(), WinError>> {
        judged(self.links.values().map(|pipe| (pipe.served && pipe.name.as_ref() == Some(name)).then(|| pipe.link.stage())))
    }

    /// `name` の最初のパイプの決めた、空きを待つミリ秒。
    ///
    /// # 契約
    /// - 拒む: サーバーの端の開いているパイプが無ければ `None`
    /// - 後: 最初に作ったときの時間 @test(sake::guests npopen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時間はどの値でも (覚えたものを返すだけ)
    #[flux_rs::spec(fn(&Pipes, &FoldedPath) -> Option<u32>)]
    fn patience(&self, name: &FoldedPath) -> Option<u32> {
        self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family.patience)
    }
}

/// `name` のパイプの段階か数が変わった。空いたか無くなったら、待っている全てのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 空きも、名前が無くなることも、待っている全てのスレッドの答えになる @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 答えを覚えた後で起こす途中で止まる
pub(super) fn stir(dll: &mut Kernel32, env: &mut Env<'_>, name: &FoldedPath) -> Result<(), End> {
    let pipes = &mut dll.pipes;
    if pipes.waiters.is_empty() {
        return Ok(());
    }
    let Some(answer) = pipes.vacancy(name) else { return Ok(()) };
    let mut woken = Vec::new();
    for (thread, waiter) in &pipes.waiters.asleep {
        if waiter.name == *name {
            woken.push((*thread, waiter.process, waiter.signal));
        }
    }
    for (thread, process, signal) in woken {
        pipes.waiters.asleep.remove(&thread);
        pipes.waiters.told.insert(thread, answer);
        env.kernel.signal(process, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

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
/// - 拒む: NULL の名前と、[`read`]・[`placed`] の拒む名前は `Unsupported`。待ちを始められなければ `End`
/// - 後: 空きがあれば TRUE (最後のエラーは変えない)。無ければ `millis` ミリ秒 (0 なら最初のパイプの決めた時間、INFINITE ならいつまでも) まで待ち、空けば TRUE、時間が過ぎれば ERROR_SEM_TIMEOUT、名前が無いか無くなれば ERROR_FILE_NOT_FOUND で FALSE。`\\.\pipe\` は ERROR_INVALID_PARAMETER、パイプの下でない名前は ERROR_BAD_PATHNAME で FALSE @test(sake::guests npopen::the_default_host_matches_windows)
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
    let name = match placed(&units).map_err(|case| unsupported(api, case))? {
        Place::Pipe(name) | Place::Host(name) => name,
        Place::Root(true) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Place::Root(false) | Place::Device(_) | Place::Elsewhere => return ctx.fail(BAD_PATHNAME, FALSE),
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

/// 名前の空きの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間の他で解けたか、合図で解けて答えが無ければ内部の不変条件の違反
/// - 後: 空いたなら TRUE、名前が無くなったなら ERROR_FILE_NOT_FOUND、時間が過ぎたなら ERROR_SEM_TIMEOUT で FALSE @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outcome: WaitOutcome) -> Result<Reply, End> {
    let thread = ctx.thread();
    let told = ctx.dll_mut().pipes.waiters.told.remove(&thread);
    ctx.dll_mut().pipes.waiters.forget(thread);
    match (told, outcome) {
        (Some(Ok(())), WaitOutcome::Signaled { .. }) => Ok(Reply::Return(TRUE)),
        (Some(Err(error)), WaitOutcome::Signaled { .. }) => ctx.fail(error, FALSE),
        (None, WaitOutcome::TimedOut) => ctx.fail(SEM_TIMEOUT, FALSE),
        (None | Some(_), WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted) => Err(state("空きの待ちの答えと解け方が合わない")),
    }
}

#[cfg(kani)]
mod proofs;
