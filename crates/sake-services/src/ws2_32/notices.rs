//! 通信の表が並べた頼み ([`sake_net_core::winsock::watching::Effect`]) を kome で行う。

use kome::{Instant, SignalOp};
use sake::win::ctx::{Ctx, DllState};
use sake::win::step::Halt;
use sake_net_core::winsock::watching::Effect;

use crate::sakenet::Sakenet;

/// 並んだ頼みを、並んだ順に行う。
pub(crate) fn settle<D: DllState<Side = Sakenet>>(ctx: &mut Ctx<'_, '_, D>) -> Result<(), Halt> {
    let now = ctx.env().started().0.nanos();
    let (_, net, _) = ctx.neighbours();
    net.machine.observe(now);
    for effect in net.machine.take_effects() {
        carry(ctx, effect)?;
    }
    Ok(())
}

/// 頼みを一つ行う。
fn carry<D: DllState<Side = Sakenet>>(ctx: &mut Ctx<'_, '_, D>, effect: Effect) -> Result<(), Halt> {
    let kernel = &mut *ctx.env().kernel;
    match effect {
        Effect::Retain(target) => kernel.retain_object(target.process, target.object)?,
        Effect::Release(target) => kernel.release_object(target.process, target.object)?,
        Effect::Signal(target) => drop(kernel.signal(target.process, target.object, SignalOp::Set(1))?),
        Effect::Lower(target) => drop(kernel.signal(target.process, target.object, SignalOp::Set(0))?),
        Effect::Alarm { number, target, at } => {
            let timer = kernel.create_timer(target.process, target.object)?;
            kernel.arm_timer(timer, Instant::from_nanos(at), None)?;
            let (_, net, _) = ctx.neighbours();
            net.machine.event_alarmed(number, timer);
        }
        Effect::Cancel(timer) => kernel.drop_timer(timer)?,
    }
    Ok(())
}
