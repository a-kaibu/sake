//! 待つ関数の表と、借りる状態。処理は [`sake_kernel32_core::wait::calls`]。

#[cfg(kani)]
mod proofs;

use kome::WaitOutcome;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, pseudo, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::{Ctx, DllState};
use sake::win::handles::Handle;
use sake::win::kernel32::{Kernel32, needs};
use sake::win::step::Guest;
use sake::win::{Env, Pending, Reply, state};
use sake_kernel32_core::wait::calls::many::{Gatherer, WaitForMultipleObjects, WaitForMultipleObjectsEx};
use sake_kernel32_core::wait::calls::single::{SignalObjectAndWait, Signaler, Sleep, SleepEx, WaitForSingleObject, WaitForSingleObjectEx};
use sake_kernel32_core::wait::calls::{Clock, Waiter};
use sake_kernel32_core::wait::handles::Lookup;
pub use sake_kernel32_core::wait::handles::{Unwaitable, Waitable};

use crate::apc::interrupted;

/// 関数の表。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "WaitForSingleObject", step(waiter) WaitForSingleObject),
    api!(Kernel32, "WaitForSingleObjectEx", step(waiter) WaitForSingleObjectEx),
    api!(Kernel32, "WaitForMultipleObjects", step(gatherer) WaitForMultipleObjects),
    api!(Kernel32, "WaitForMultipleObjectsEx", step(gatherer) WaitForMultipleObjectsEx),
    api!(Kernel32, "SignalObjectAndWait", step(signaler) SignalObjectAndWait),
    api!(Kernel32, "Sleep", step(clock) Sleep),
    api!(Kernel32, "SleepEx", step(clock) SleepEx),
];

/// 時間だけを待つ関数の借りる状態。
const fn clock<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Clock<'a> {
    let now = ctx.now();
    Clock { periods: &ctx.core().periods, now }
}

/// 待つ関数の借りる状態と、ゲストのメモリと kome の入口。
fn split<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Kernel32>) -> (Waiter<'a>, &'a mut Env<'e>) {
    let (now, process, thread) = (ctx.now(), ctx.process(), ctx.thread());
    let (Kernel32 { mutexes, pipes, .. }, core, env) = ctx.parts();
    let core = &*core;
    (Waiter { lookup: Lookup { handles: &core.handles, outside: core, ends: pipes, process }, mutexes, clock: Clock { periods: &core.periods, now }, thread }, env)
}

/// 一つの対象を待つ関数の借りる状態。
fn waiter<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Waiter<'a> {
    split(ctx).0
}

/// 複数の対象を待つ関数の借りる状態。
fn gatherer<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Gatherer<'a> {
    let process = ctx.process();
    let (waiter, env) = split(ctx);
    Gatherer { waiter, guest: Guest::new(env, process) }
}

/// 合図してから待つ関数の借りる状態。
fn signaler<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Signaler<'a> {
    let process = ctx.process();
    let (waiter, env) = split(ctx);
    Signaler { waiter, kernel: env.kernel, process }
}

/// 開いているハンドル `handle` を待つときの中身 ([`Lookup::opened`])。
///
/// # 契約
/// - 拒む: スレッドのハンドルに記録が無ければ内部の不変条件の違反
/// - 後: [`Lookup::opened`] の答え @test(sake::guests msgwait::the_default_host_matches_windows)
pub fn waitable<D: DllState>(ctx: &Ctx<'_, '_, D>, handle: u32) -> Result<Waitable, End> {
    Lookup { handles: &ctx.core().handles, outside: ctx.core(), ends: needs::pipes(ctx), process: ctx.process() }.opened(Handle(handle)).map_err(|_| state("待つハンドルの記録が無い"))
}

/// スレッドの置き場の待ち (SetThreadpoolWait) が断るときの例外に入る、無いハンドルの状態 (STATUS_INVALID_HANDLE)。
const STATUS_INVALID_HANDLE: u32 = 0xC000_0008;

/// 写像と、待つ権利の無いスレッドのハンドルの状態 (STATUS_ACCESS_DENIED)。
const STATUS_ACCESS_DENIED: u32 = 0xC000_0022;

/// ミューテックスのハンドルの状態 (guest/tptimer.golden の wait.mutex)。
const STATUS_MUTANT_REFUSED: u32 = 0xC000_00F1;

/// 待てる中身 `target` を、スレッドの置き場の待ちに置けない状態 (0 なら置ける)。扱わない中身は `Err`。
///
/// # 契約
/// - 拒む: [`Waitable::Refused`] なら、その使い方の `Err`
/// - 後: 合図は 0、mutex は 0xC00000F1、無いハンドルは STATUS_INVALID_HANDLE、写像と、待つ権利の無いスレッドのハンドルは STATUS_ACCESS_DENIED @kani(pool_wait_refusals) @test(sake::guests tptimer::the_default_host_matches_windows)
const fn refusal(target: &Waitable) -> Result<u32, Kernel32Case> {
    match target {
        Waitable::Object(_) => Ok(0),
        Waitable::Mutex(_) => Ok(STATUS_MUTANT_REFUSED),
        Waitable::Ourselves => Err(Kernel32Case::WaitProcess),
        Waitable::Failed(Unwaitable::Missing) => Ok(STATUS_INVALID_HANDLE),
        Waitable::Failed(Unwaitable::Section | Unwaitable::Forbidden) => Ok(STATUS_ACCESS_DENIED),
        Waitable::Refused(case) => Err(*case),
    }
}

/// `WaitRefusal(handle)`: kernelbase.dll の SetThreadpoolWait だけが呼ぶ、`handle` を待ちに置けない状態。
///
/// # 契約
/// - 拒む: 疑似ハンドルと、[`waitable`] が扱わない使い方とするハンドルなら `Unsupported`
/// - 後: [`refusal`] の状態。最後のエラーは変えない @test(sake::guests tptimer::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle,)) -> Result<Reply, End>)]
pub(crate) fn wait_refusal(ctx: &mut Ctx<'_, '_, Kernel32>, (handle,): (Handle,)) -> Result<Reply, End> {
    const API: &str = "SetThreadpoolWait";
    pseudo(API, handle.0)?;
    let target = waitable(ctx, handle.0)?;
    refusal(&target).map(Reply::Return).map_err(|case| unsupported(API, case))
}

/// kernel32 の関数の待ち `pending` が解けた。
///
/// # 契約
/// - 拒む: 他の関数の待ちなら内部の不変条件の違反。それぞれの待ちの続きの拒むもの
/// - 後: 待っていた関数の答え @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — それぞれの待ちの続きの失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, pending: Pending, outcome: WaitOutcome) -> Result<Reply, End> {
    let thread = ctx.thread();
    if matches!(outcome, WaitOutcome::Interrupted) {
        return interrupted(ctx, pending);
    }
    match pending {
        Pending::Section { .. } => crate::sync::woken(outcome),
        Pending::Park { address, mark } => crate::park::woken(ctx, thread, (Va::new(address), mark), outcome),
        Pending::Port { port, want } => crate::ports::woken_by(ctx, thread, port, want, outcome),
        Pending::Overlapped { io } => crate::overlapped::woken(ctx, io),
        Pending::PipeName => crate::pipe::waits::woken(ctx, outcome),
        Pending::Pipe { outs, notice } => crate::pipe::woken(ctx, outs, notice, outcome),
        Pending::FileLock { notice } => crate::lockex::woken(ctx, notice, outcome),
        Pending::Step | Pending::Loader { .. } | Pending::Heap { .. } | Pending::Service | Pending::Leaf(_) | Pending::Transfer { .. } | Pending::Whole { .. } => Err(state("続きを持つ kernel32 の待ちでない")),
    }
}

