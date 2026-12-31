//! スレッドを待たせる頼み ([`Wait`]) の運び方。待つ間の続きは、スレッドの状態が合図と一緒に持つ ([`Parked`])。

use core::fmt::Debug;

use kome::{Interruptible, ObjectId, ThreadId, WaitOutcome, WaitStart};
use sake_save::Save;
use sake_winapi::wait::{Signals, Wait, Woken};

use super::{Arrived, Called, Carried, Carry, Keep, Resume};
use crate::end::{End, or_limit};
use crate::win::api::At;
use crate::win::callback::Then;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::apc;
use crate::win::leaf::Loans;
use crate::win::{Core, Env, Pending, Reply, Windows, state};

/// 待っているスレッドの、待つ合図と続き。
#[derive(Clone, Debug, Save)]
pub(in crate::win) struct Parked {
    /// 待つ合図。
    signals: Signals,
    /// 続き。
    resume: Resume,
}

impl Core {
    /// どれかのスレッドが `signal` を待っているか。
    pub(in crate::win) fn awaits(&self, signal: ObjectId) -> bool {
        self.threads.values().filter_map(|thread| thread.parked.as_ref()).any(|parked| parked.signals.as_slice().contains(&signal))
    }

    /// 待ちの解けたスレッド `thread` の続きを取り出す。
    fn unpark(&mut self, thread: ThreadId) -> Result<Resume, End> {
        let parked = self.threads.get_mut(&thread).and_then(|entry| entry.parked.take());
        parked.map(|parked| parked.resume).ok_or(state("待ちの続きを持たないスレッド"))
    }
}

impl<D: DllState> Carry<D> for Wait {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D>, keep: Keep<N>) -> Result<Carried<Woken, N>, End> {
        let thread = ctx.thread();
        let (win, env) = ctx.whole();
        let interruptible = if self.alertable {
            if let Some(picked) = apc::pick((&mut win.own.kernel32, &mut win.core, &mut *env), thread) {
                // ポートで待つスレッドは、手続きを呼ぶ前に並びから外れて動き出す (guest/iocp.golden の port)。
                win.own.kernel32.ports.alerted(thread);
                return Ok(Carried::Later(picked.call(Then::Step(Called::Alerts(keep.resume())))));
            }
            Interruptible::Yes
        } else {
            Interruptible::No
        };
        match or_limit(env.kernel.wait(thread, self.signals.as_slice(), self.mode, self.deadline, interruptible))? {
            Ok(WaitStart::Done(outcome)) => Ok(Carried::Now(outcome.into(), keep)),
            Ok(WaitStart::Blocked) => {
                let entry = win.core.threads.get_mut(&thread).ok_or(state("待つスレッドの状態が無い"))?;
                entry.parked = Some(Parked { signals: self.signals, resume: keep.resume() });
                Ok(Carried::Later(Reply::Block(Pending::Step)))
            }
            Err(_) => Ok(Carried::Now(Woken::Refused, keep)),
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<Woken, End> {
        match arrived {
            Arrived::Woken(woken) => Ok(woken),
            Arrived::Returned(..) | Arrived::Long(..) => Err(state("待ちの続きに、手続きの戻りが届いた")),
        }
    }
}

/// `at` のスレッドの待ちが `outcome` で解けた。中断なら、積まれた手続きを全て呼んでから続ける。
pub(in crate::win) fn woken(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At, outcome: WaitOutcome) -> Result<Reply, End> {
    let resume = win.core.unpark(at.thread)?;
    match outcome {
        WaitOutcome::Interrupted => alerted(loans, (win, env), at, resume),
        WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled | WaitOutcome::TimedOut => resume.run(loans, (win, env), at, Arrived::Woken(outcome.into())),
    }
}

/// `at` のスレッドに積まれた手続きの残りを呼ぶ。全て呼び終えていれば `resume` へ続く。
pub(in crate::win) fn alerted(loans: &mut Loans<'_>, (win, env): (&mut Windows, &mut Env<'_>), at: At, resume: Resume) -> Result<Reply, End> {
    win.own.kernel32.ports.alerted(at.thread);
    match apc::pick((&mut win.own.kernel32, &mut win.core, &mut *env), at.thread) {
        Some(picked) => Ok(picked.call(Then::Step(Called::Alerts(resume)))),
        None => resume.run(loans, (win, env), at, Arrived::Woken(Woken::Alerted)),
    }
}
