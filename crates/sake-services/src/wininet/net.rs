//! 通信の頼み ([`NetAsk`]) の運び方。通信の表は ws2_32 と同じ一つで、表を変えたら止まっている全てのスレッドを起こす。

use core::fmt::Debug;

use kome::{Deadline, Instant, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode};
use sake::end::{End, or_limit};
use sake_num::{Absent, OrAbsent as _};
use sake::win::ctx::{Ctx, DllState};
use sake::win::leaf::Loans;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Env, Windows, state};
use sake_save::Save;
use sake_winapi::wait::{Signals, Wait, Woken};
use sake_wininet_core::http::send::NetAsk;

use super::Wininet;

impl Carry<Wininet> for NetAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Wininet>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        match self {
            Self::Ring => {
                ring(ctx)?;
                Ok(Carried::Now((), keep))
            }
            Self::Wait(deadline) => {
                let thread = ctx.thread();
                let process = ctx.process();
                let bell = bell(ctx, thread)?;
                let (_, net, _) = ctx.neighbours();
                net.blocked.insert((process, thread), bell);
                let deadline = deadline.map(|at| Deadline::At(Instant::from_nanos(at))).absent(Absent::Unset, Deadline::Never);
                let wait = Wait { signals: Signals::One(bell), mode: WaitMode::Any, deadline, alertable: false };
                Ok(match wait.carry(ctx, keep)? {
                    Carried::Now(_, keep) => Carried::Now((), keep),
                    Carried::Later(reply) => Carried::Later(reply),
                })
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<(), End> {
        match arrived {
            Arrived::Woken(Woken::Signaled(_) | Woken::TimedOut) => Ok(()),
            Arrived::Returned(..) | Arrived::Woken(_) => Err(state("鈴を待つ続きに、別の知らせが届いた")),
        }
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
