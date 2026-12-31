//! 通信の頼み ([`NetAsk`]) の運び方。通信の表は ws2_32 と同じ一つで、表を変えたら止まっている全てのスレッドを起こす。

use core::fmt::Debug;

use kome::{SignalMode, SignalOp, SignalSpec, ThreadId};
use sake::end::{End, or_limit};
use sake::win::ctx::{Ctx, DllState};
use sake::win::leaf::Loans;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Env, Windows, state};
use sake_save::Save;
use sake_wininet_core::http::send::{NetAsk, Request};

use super::Wininet;
use crate::sakenet::{park, rung};

impl Carry<Wininet> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Wininet>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Net(ask) => ask.carry(ctx, keep),
            Self::Tell(invoke) => match invoke.carry(ctx, keep)? {
                Carried::Later(reply) => Ok(Carried::Later(reply)),
                Carried::Now(..) => Err(state("状態の知らせの手続きはその場で戻らない")),
            },
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        match arrived {
            // 手続きは戻り値を持たない
            Arrived::Returned(..) | Arrived::Long(..) => Ok(()),
            Arrived::Woken(_) | Arrived::Whole(_) => rung(arrived),
        }
    }
}

impl Carry<Wininet> for NetAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Wininet>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Ring => {
                ring(ctx)?;
                Ok(Carried::Now((), keep))
            }
            Self::Wait(deadline) => {
                let thread = ctx.thread();
                let bell = bell(ctx, thread)?;
                park(ctx, (bell, deadline), keep)
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        rung(arrived)
    }
}

/// 止まっている全てのスレッドの鈴を鳴らす。
fn ring(ctx: &mut Ctx<'_, '_, Wininet>) -> Result<(), End> {
    let (_, net, env) = ctx.neighbours();
    for bell in net.bells() {
        env.kernel.signal(bell.process, bell.object, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 呼んだスレッドの鈴。無ければ作る。
fn bell(ctx: &mut Ctx<'_, '_, Wininet>, thread: ThreadId) -> Result<kome::ObjectId, End> {
    let process = ctx.process();
    let (wininet, _, env) = ctx.neighbours();
    if let Some(&bell) = wininet.bells.get(&thread) {
        return Ok(bell);
    }
    let bell = or_limit(env.kernel.create_object(process, SignalSpec::new(SignalMode::Consume, 1)))?.map_err(End::Limit)?;
    wininet.bells.insert(thread, bell);
    Ok(bell)
}

/// 終わったスレッドの鈴を返す。
pub(super) fn thread_ended(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<(), End> {
    let process = win.process();
    let (wininet, net, _) = Wininet::lend(loans, process).ok_or(state("wininet の状態"))?;
    net.blocked.remove(&(process, thread));
    if let Some(bell) = wininet.bells.remove(&thread) {
        env.kernel.release_object(process, bell)?;
    }
    Ok(())
}
