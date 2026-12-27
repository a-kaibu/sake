//! 16 ビットの形で走るスレッドの実行 (sake-cpu の segmented の参照実行器)。

use sake_kernel32_core::counts::Tally;
use sake_kernel32_core::counts::Allowance;
use crate::win::leaf::Leaves;
use kome::{RunPermit, Stop, ThreadFate};
use sake_cpu::segmented::SegCpu;
use sake_cpu::segmented::exec::{self, FarGate, Stop as Stopped};

use super::{Executor, Runtime};
use crate::end::{Broken, End};
use crate::host::Host;
use crate::mem::Memory;
use crate::win::Windows;
use crate::win::win16::World16;

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// [`Runtime::slice`] と同じく、実行権を借りて 16 ビットの命令を実行し、止まった理由を処理する。
    ///
    /// # 契約
    /// - 拒む: メモリの経路か kome の障害なら `End`
    /// - 後: 16 ビットの命令を予算まで実行し、入口か例外で止まったら [`Windows::stopped16`] に渡す。実行した命令の数を返す @test(sake::win16 a_task_starts_with_its_registers)
    /// - 失敗: 変えうる self, win — 実行した後で止まる
    #[flux_rs::spec(fn(&mut Self, &mut Windows, RunPermit, SegCpu, FarGate) -> Result<u64, End>)]
    pub(super) fn slice16(&mut self, win: &mut Windows, permit: RunPermit, mut cpu: SegCpu, gate: FarGate) -> Result<u64, End> {
        let thread = permit.thread();
        let budget = Allowance { granted: permit.budget().get(), limit: self.state.step_limit, used: self.state.steps }.allowed();
        let memory = Memory::new(&self.kernel, win.process(), &mut self.backings, &mut self.region).in_run(&permit);
        let mut world = World16 { memory, win };
        let ran = exec::run(&mut cpu, &mut world, Some(gate), budget);
        if let Some(broken) = world.memory.broken() {
            return Err(End::Broken(Broken::Memory(broken)));
        }
        let fault = world.memory.fault();
        self.state.steps = Tally { sum: self.state.steps, more: ran.steps }.total();
        self.host.ran(self.state.drawn.with(ran.steps));
        win.set_segmented(thread, cpu)?;
        let stop = match ran.stop {
            Stopped::Budget if ran.steps >= permit.budget().get() => Stop::BudgetExhausted,
            Stopped::Budget => Stop::Yielded,
            Stopped::Memory(_) => Stop::Fault(fault.ok_or(End::Broken(Broken::State("メモリの失敗の理由が無い")))?),
            Stopped::Gate(_) | Stopped::Exception(_) | Stopped::Interrupt(_) | Stopped::SingleStep | Stopped::Halt | Stopped::Unsupported(_) | Stopped::TimeStamp => Stop::Trap,
        };
        match self.hand_in(win, permit, stop, ran.steps)? {
            ThreadFate::Ready | ThreadFate::Exited(_) => {}
            ThreadFate::Servicing => {
                let (mut env, mut loans) = self.entered(win)?;
                win.stopped16(&mut loans, &mut env, thread, ran.stop)?;
            }
        }
        Ok(ran.steps)
    }
}
