//! x64 の形で走るスレッドの実行 (実行器の [`Executor::run_x64`])。

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Allowance;
use crate::win::leaf::Leaves;
use kome::{RunPermit, Stop, ThreadFate};
use sake_isa::{Addr64, Gate};
use sake_x64::Cpu;
use sake_x64::exec::Exit;

use super::{Executor, Runtime};
use crate::end::{Broken, End};
use crate::host::Host;
use crate::mem::Memory;
use crate::win::{GATE_FIRST, GATE_LAST, Windows};

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// [`Runtime::slice`] と同じく、実行権を借りて x64 の命令を実行し、止まった理由を処理する。
    ///
    /// # 契約
    /// - 拒む: メモリの経路か kome の障害なら `End`
    /// - 後: x64 の命令を予算まで実行し、入口か例外で止まったら [`Windows::stopped64`] に渡す。実行した命令の数を返す @test(sake::win64 every_listed_function_is_called)
    /// - 失敗: 変えうる self, win — 実行した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit, Cpu) -> Result<u64, End>)]
    pub(super) fn slice64(&mut self, win: &mut Windows, permit: RunPermit, mut cpu: Cpu) -> Result<u64, End> {
        let thread = permit.thread();
        let budget = Allowance { granted: permit.budget().get(), limit: self.state.step_limit, used: self.state.steps }.allowed();
        let blocks = X::blocks_x64(&self.region);
        let mut memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region).with_blocks(blocks).in_run(&permit);
        let gate = Gate { first: Addr64::new(u64::from(GATE_FIRST)), last: Addr64::new(u64::from(GATE_LAST)) };
        let ran = self.executor.run_x64(&mut cpu, &mut memory, Some(gate), budget);
        if let Some(broken) = memory.broken() {
            return Err(End::Broken(Broken::Memory(broken)));
        }
        let fault = memory.fault();
        let ran = ran.map_err(|broken| End::Broken(Broken::Executor(broken)))?;
        self.state.steps = Tally { sum: self.state.steps, more: ran.steps }.total();
        self.host.ran(self.state.drawn.with(ran.steps));
        win.set_task64(thread, cpu)?;
        let stop = match ran.exit {
            Exit::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Exit::Budget => Stop::Yielded,
            Exit::Fault(_) => Stop::Fault(fault.ok_or(End::Broken(Broken::State("メモリの失敗の理由が無い")))?),
            Exit::Gate(_) | Exit::Trap(_) | Exit::Syscall | Exit::Unsupported(_) | Exit::TimeStamp | Exit::LoadSegment(_) | Exit::System(_) | Exit::Far(_) => Stop::Trap,
        };
        match self.hand_in(win, permit, stop, ran.steps)? {
            ThreadFate::Ready | ThreadFate::Exited(_) => {}
            ThreadFate::Servicing => {
                let (mut env, mut loans) = self.entered(win)?;
                win.stopped64(&mut loans, &mut env, thread, ran.exit, fault)?;
            }
        }
        Ok(ran.steps)
    }
}
