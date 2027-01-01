//! 待機可能タイマの関数 ([`sake_kernel32_core::wait::timer::calls`]) の触る所を、呼び出しの文脈にする。
//!
//! 合わせるときは合図を 0 に戻し、期限 ([`due_instant`]) 以後の最初の時計の割り込み ([`expiry_nanos`]。高分解能のタイマは
//! 期限そのもの) にタイマを合わせ、周期が正ならその周期で繰り返す ([`crate::win::kernel32::cycles`])。完了の手続きは、
//! 合わせたスレッドが警告可能に待つときに呼ぶ ([`crate::win::kernel32::apc`])。

use kome::{Instant, ObjectId, SignalOp};
use sake_kernel32_core::wait::timer::calls::{Armed, Timers};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use super::{Routine, Stage, Waitable, due_instant, timer_of};
use crate::end::or_limit;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::cycles::{Cycle, Pace};
use crate::win::kernel32::needs;
use crate::win::state;
use crate::win::step::stopped;
use crate::win::ticks::expiry_nanos;

/// 呼び出しの文脈を、待機可能タイマの関数の触る所にする。
pub fn timers<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Timers {
    ctx
}

fn missing() -> Halt {
    stopped(state("待機可能タイマの状態が無い"))
}

impl Timers for Ctx<'_, '_, Kernel32> {
    fn timer(&mut self, api: &'static str, handle: Handle) -> Result<Result<ObjectId, WinError>, Halt> {
        timer_of(self, api, handle.0).map_err(stopped)
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn arm(&mut self, object: ObjectId, Armed { due, period, routine, argument }: Armed) -> Result<bool, Halt> {
        let wall = self.env().host.wall().utc;
        let due = due_instant(self.now(), wall, due);
        let (process, thread) = (self.process(), self.thread());
        let waitable = *self.dll().waitables.table.get(&object).ok_or_else(missing)?;
        let interval = waitable.grid.interval(&self.core().periods);
        // 今ちょうどの割り込みも、次に時刻を進めるときに通知する。時刻が過ぎたことと通知したことを同じにする ([`super::Waitables::owner_ended`])。
        let expiry = Instant::from_nanos(expiry_nanos(due.nanos(), interval).max(self.now().nanos().saturating_add(1)));
        if or_limit(self.env().kernel.arm_timer(waitable.timer, expiry, None)).map_err(stopped)?.is_err() {
            return Ok(false);
        }
        let (Kernel32 { waitables, .. }, core, env) = self.parts();
        let routine = if routine.get() == 0 {
            None
        } else {
            waitables.sets = waitables.sets.checked_add(1).ok_or_else(|| stopped(state("完了の手続きを設定した数")))?;
            Some(Routine { thread, target: routine, argument, set: waitables.sets, stage: Stage::Armed })
        };
        waitables.table.insert(object, Waitable { at: Some(expiry), routine, ..waitable });
        core.cycles.set(waitable.timer, period.map(|period| Cycle { process: waitable.owner, object, grid: waitable.grid, pace: Pace { due: due.nanos(), period, interval } }));
        env.kernel.signal(process, object, SignalOp::Set(0)).map_err(|error| stopped(error.into()))?;
        Ok(true)
    }

    fn disarm(&mut self, object: ObjectId) -> Result<(), Halt> {
        let waitable = self.dll_mut().waitables.table.get_mut(&object).ok_or_else(missing)?;
        waitable.at = None;
        waitable.routine = None;
        let timer = waitable.timer;
        needs::cycles_mut(self).take(timer);
        self.env().kernel.disarm_timer(timer).map_err(|error| stopped(error.into()))?;
        Ok(())
    }
}
