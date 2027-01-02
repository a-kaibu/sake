//! 呼んだスレッドの鈴と、止まっているスレッドを起こす所。
//!
//! 止まるスレッドは自分の鈴で待ち、表 ([`crate::sakenet`]) が変わるたびに起きて確かめ直す。

use kome::{ObjectId, SignalMode, SignalOp, SignalSpec};
use sake::end::{End, or_limit};
use sake::win::ctx::Ctx;
use sake::win::step::ended;
use sake::win::leaf::Bell;

use crate::ws2_32::Ws2_32;
use crate::ws2_32::notices::settle;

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
    settle(ctx).map_err(|halt| ended("ws2_32", halt))?;
    let bells = ctx.beside().dll_mut().bells();
    ring(ctx, &bells)
}
