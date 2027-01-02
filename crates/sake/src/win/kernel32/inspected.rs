//! プロセスを調べる処理 ([`sake_kernel32_core::thread::calls::processes::inquiry`]) の触る所を、呼び出しの文脈にする。

use kome::ProcessId;
use sake_kernel32_core::process::working::Limits;
use sake_kernel32_core::thread::calls::processes::inquiry::Inspected;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs::id_of;
use crate::win::step::stopped;

/// 呼び出しの文脈を、プロセスを調べる関数の触る所にする。
pub fn inspected<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Inspected {
    ctx
}

impl Inspected for Ctx<'_, '_, Kernel32> {
    fn caller(&self) -> Result<u32, Halt> {
        id_of(self, self.thread()).map_err(stopped)
    }

    fn image(&self, process: ProcessId) -> Option<(&str, &[u8])> {
        let text = &self.view().kernel32_of(process)?.process_text;
        Some((&text.exe_path, &text.exe_ansi))
    }

    fn limits(&self, process: ProcessId) -> Option<Limits> {
        self.view().kernel32_of(process).map(|state| state.choices.working_set)
    }

    fn set_limits(&mut self, process: ProcessId, limits: Limits) -> bool {
        self.place_working_set(process, limits)
    }

    fn pid(&self) -> u32 {
        self.core().pid
    }

    fn pid_of_thread(&self, thread: u32) -> Option<u32> {
        let found = self.thread_numbered(thread)?;
        self.guest_ids(found).ok().map(|(process, _)| process)
    }

    fn pid_of(&self, process: ProcessId) -> Option<u32> {
        self.view().core_of(process).map(|core| core.pid)
    }
}
