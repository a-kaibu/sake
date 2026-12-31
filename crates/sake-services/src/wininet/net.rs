//! 通信の頼み ([`NetAsk`]) の運び方。通信の表は ws2_32 と同じ一つで、表を変えたら止まっている全てのスレッドを起こす。

use core::fmt::Debug;

use kome::{Deadline, Instant, Interruptible, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};
use sake::guest::Va;
use sake::win::api::At;
use sake::win::step::{self, served};
use sake::win::{Pending, Reply};
use sake_num::{Absent, OrAbsent as _};
use sake::end::{End, or_limit};
use sake::win::ctx::{Ctx, DllState};
use sake::win::leaf::{Loans, enter};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Env, Windows, state};
use sake_save::Save;
use sake_wininet_core::http::send::{NetAsk, Request, Turn, Worker, turn};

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
            Self::Wake => {
                worker(ctx)?;
                ring(ctx)?;
                Ok(Carried::Now((), keep))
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

/// 非同期の仕事の裏のスレッド。無ければ作り、通信の表が変わるたびに起こすものにする。
fn worker(ctx: &mut Ctx<'_, '_, Wininet>) -> Result<(), End> {
    if ctx.dll().jobs.worker.is_some() {
        return Ok(());
    }
    let (win, env) = ctx.whole();
    let (thread, wake) = win.start_service(env, Va::new(Windows::wave_service_gate()), 0)?;
    let process = ctx.process();
    let (wininet, net, _) = ctx.neighbours();
    net.blocked.insert((process, thread), wake);
    wininet.jobs.worker = Some(Worker { thread, wake });
    Ok(())
}

/// 裏のスレッド `thread` の一回分。wininet のスレッドでなければ `None`。
///
/// # 契約
/// - 拒む: 仕事の処理の拒むもの
/// - 後: 知らせの手続きの呼び出しか、次の仕事までの眠り @test(sake::guests wininetasync::the_default_host_matches_windows)
pub(super) fn serve(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), thread: ThreadId) -> Result<Option<Reply>, End> {
    let Some((wininet, _, _)) = Wininet::lend(loans, win.process()) else { return Err(state("wininet の状態")) };
    let Some(worker) = wininet.jobs.worker.filter(|worker| worker.thread == thread) else { return Ok(None) };
    let ctx = &mut enter::<Wininet>(loans, (win, env), At { thread, eip: Windows::wave_service_gate() })?;
    loop {
        let at = ctx.at();
        let turn = turn(&mut super::sending(ctx));
        match turn {
            Ok(Turn::Call(invoke)) => return Ok(Some(served(invoke))),
            Ok(Turn::Ring) => ring(ctx)?,
            Ok(Turn::Sleep(deadline)) => {
                let deadline = deadline.map(|at| Deadline::At(Instant::from_nanos(at))).absent(Absent::Unset, Deadline::Never);
                let (_, _, env) = ctx.parts();
                match or_limit(env.kernel.wait(thread, &[worker.wake], WaitMode::Any, deadline, Interruptible::No))? {
                    Ok(WaitStart::Blocked) => return Ok(Some(Reply::Block(Pending::Service))),
                    Ok(WaitStart::Done(_)) => {}
                    Err(resource) => return Err(End::Limit(resource)),
                }
            }
            Err(halt) => return step::halted("wininet の非同期の仕事", at, halt).map(Some),
        }
    }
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
