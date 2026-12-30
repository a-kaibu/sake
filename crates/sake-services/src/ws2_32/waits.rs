//! 呼んだスレッドの鈴と、`getaddrinfo` の答え待ち。
//!
//! 止まるスレッドは自分の鈴で待ち、表 ([`crate::sakenet`]) が変わるたびに起きて確かめ直す。

use kome::{ObjectId, SignalMode, SignalOp, SignalSpec, WaitOutcome};
use sake::end::{End, or_limit};
use sake::win::api::At;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Bell, Loans, Waits, enter};
use sake::win::{Env, Reply, Windows, state};

use crate::ws2_32::Ws2_32;
use crate::ws2_32::resolve;

/// 待ちの続き。
pub(super) const WAITS: Waits = Waits { woken, forget };

fn woken(loans: &mut Loans<'_>, process: (&mut Windows, &mut Env<'_>), at: At, _: WaitOutcome) -> Result<Reply, End> {
    let mut ctx: Ctx<'_, '_, Ws2_32> = enter(loans, process, at)?;
    let thread = ctx.thread();
    let process = ctx.core().process;
    ctx.beside().dll_mut().blocked.remove(&(process, thread));
    resolve::resumed(&mut ctx)
}

fn forget(loans: &mut Loans<'_>, win: &mut Windows, thread: kome::ThreadId) -> Result<(), End> {
    let process = win.process();
    let (ws2, net, _) = <Ws2_32 as sake::win::ctx::DllState>::lend(loans, process).ok_or(state("ws2_32 の状態"))?;
    if let Some(looking) = ws2.looking.remove(&thread) {
        net.machine.forget_lookup(looking.lookup);
    }
    net.blocked.remove(&(process, thread));
    Ok(())
}

/// 呼んだスレッドの鈴。無ければ作る。
pub(super) fn bell(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<ObjectId, End> {
    let thread = ctx.thread();
    if let Some(&bell) = ctx.dll().bells.get(&thread) {
        return Ok(bell);
    }
    let process = ctx.core().process;
    let bell = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    ctx.dll_mut().bells.insert(thread, bell);
    Ok(bell)
}

/// 鈴 `bells` を鳴らす。
pub(super) fn ring(ctx: &mut Ctx<'_, '_, Ws2_32>, bells: &[Bell]) -> Result<(), End> {
    for bell in bells {
        ctx.env().kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 表が変わったので、止まっているスレッドを全て起こす。
pub(super) fn changed(ctx: &mut Ctx<'_, '_, Ws2_32>) -> Result<(), End> {
    let bells = ctx.beside().dll().bells();
    ring(ctx, &bells)
}
