//! 待つ関数の表と、借りる状態。処理は [`sake_kernel32_core::wait::calls`]。

use kome::WaitOutcome;
use sake::end::End;
use sake::win::api::{Api, api};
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
fn clock<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Clock<'a> {
    let now = ctx.env().started();
    Clock { periods: &ctx.core().periods, now }
}

/// 待つ関数の借りる状態と、ゲストのメモリと kome の入口。
fn split<'a, 'e>(ctx: &'a mut Ctx<'_, 'e, Kernel32>) -> (Waiter<'a>, &'a mut Env<'e>) {
    let (now, process, thread) = (ctx.env().started(), ctx.process(), ctx.thread());
    let (Kernel32 { mutexes, pipes, .. }, core, env) = ctx.parts();
    let core = &*core;
    (Waiter { lookup: Lookup { handles: &core.handles, outside: core, ends: pipes, process }, mutexes, clock: Clock { periods: &core.periods, now }, thread }, env)
}

/// ハンドルを待てるかだけを見る関数の借りる状態。
pub(crate) fn lookup<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Lookup<'a> {
    split(ctx).0.lookup
}

/// 一つの対象を待つ関数の借りる状態。
fn waiter<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Waiter<'a> {
    split(ctx).0
}

/// 複数の対象を待つ関数の借りる状態。
pub fn gatherer<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Gatherer<'a> {
    let process = ctx.process();
    let (waiter, env) = split(ctx);
    Gatherer { waiter, guest: Guest::new(env, process) }
}

/// 合図してから待つ関数の借りる状態。
pub(crate) fn signaler<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Signaler<'a> {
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

/// kernel32 の関数の待ち `pending` が解けた。
///
/// # 契約
/// - 拒む: 他の関数の待ちなら内部の不変条件の違反。それぞれの待ちの続きの拒むもの
/// - 後: 待っていた関数の答え @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests iocp::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — それぞれの待ちの続きの失敗
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, pending: Pending, outcome: WaitOutcome) -> Result<Reply, End> {
    if matches!(outcome, WaitOutcome::Interrupted) {
        return Err(state("中断を受け付けない待機が中断された"));
    }
    match pending {
        Pending::Overlapped { io } => crate::overlapped::woken(ctx, io),
        Pending::Pipe { outs, notice } => crate::pipe::woken(ctx, outs, notice, outcome),
        Pending::Step | Pending::Loader { .. } | Pending::Heap { .. } | Pending::Service | Pending::Leaf(_) | Pending::Transfer { .. } | Pending::Whole { .. } => Err(state("続きを持つ kernel32 の待ちでない")),
    }
}

