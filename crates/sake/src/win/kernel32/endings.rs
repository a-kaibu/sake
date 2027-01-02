//! 終わりと手続きを積む処理 ([`sake_kernel32_core::thread::calls`]) の触る所を、呼び出しの文脈にする。

use kome::{ExitCode, ProcessId};
use sake_kernel32_core::thread::calls::ending::Ending;
use sake_kernel32_core::thread::calls::processes::ending::Ending as ProcessEnding;
use sake_kernel32_core::thread::calls::queueing::Queueing;
use sake_winapi::args::{ExitNumber, Param};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::win::ThreadId;
use crate::win::ctx::Ctx;
use crate::win::kernel32::apc::{Apc, stir};
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 呼び出しの文脈を、スレッドの終わりの関数の触る所にする。
pub fn thread_endings<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Ending {
    ctx
}

/// 呼び出しの文脈を、プロセスの終わりの関数の触る所にする。
pub fn process_endings<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn ProcessEnding {
    ctx
}

/// 呼び出しの文脈を、手続きを積む関数の触る所にする。
pub fn queueing<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Queueing {
    ctx
}

impl Ending for Ctx<'_, '_, Kernel32> {
    fn living(&self) -> usize {
        needs::thread_count(self)
    }

    fn kill(&mut self, thread: ThreadId, code: ExitNumber) -> Result<(), Halt> {
        Ok(self.env().kernel.terminate_thread(thread, ExitCode::new(u64::from(code.0)))?)
    }

    fn child_code(&self, process: ProcessId) -> Result<Option<u32>, Halt> {
        self.main_thread_exit_code(process).map_err(stopped)
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}

impl ProcessEnding for Ctx<'_, '_, Kernel32> {
    fn kill(&mut self, child: ProcessId, code: ExitNumber) -> Result<(), Halt> {
        Ok(self.env().kernel.exit_process(child, ExitCode::new(u64::from(code.0)))?)
    }
}

impl Queueing for Ctx<'_, '_, Kernel32> {
    fn queue(&mut self, thread: ThreadId, routine: Va, Param(data): Param) -> Result<(), Halt> {
        self.dll_mut().apcs.push(thread, Apc { routine, data, timer: None });
        needs::begin_at_gate(self, thread).map_err(stopped)?;
        if stir(self.env().kernel, thread).map_err(stopped)? {
            self.dll_mut().apcs.stirred.push(thread);
        }
        Ok(())
    }
}
