//! プロセスの割り当ての処理 ([`sake_kernel32_core::thread::calls::processes`]) の触る所を、呼び出しの文脈にする。

use kome::ProcessId;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::thread::affinity::Mask;
use sake_kernel32_core::thread::calls::processes::Processes;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::step::stopped;

/// 呼び出しの文脈を、プロセスの割り当ての関数の触る所にする。
pub fn processes<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Processes {
    ctx
}

impl Processes for Ctx<'_, '_, Kernel32> {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn own(&self) -> ProcessId {
        self.process()
    }

    fn exit_code(&self, process: ProcessId) -> Result<Option<u32>, Halt> {
        self.process_exit_code(process).map_err(stopped)
    }

    fn affinity(&self, process: ProcessId) -> Result<Mask, Halt> {
        self.process_affinity(process).map_err(stopped)
    }

    fn confine(&mut self, process: ProcessId, mask: Mask) -> Result<(), Halt> {
        self.confine_process(process, mask).map_err(stopped)
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}
