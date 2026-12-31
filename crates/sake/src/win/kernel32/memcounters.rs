//! プロセスのメモリの量 ([`sake_kernel32_core::memory::counters::calls`]) と、読み込まれているモジュールの一覧
//! ([`sake_kernel32_core::modules::calls`]) の触る所を、呼び出しの文脈にする。
//!
//! sake は確定したページを全て使っているものとし、作業セットは実体を対応づけた量 ([`kome::Kernel::mapped_bytes`])。
//! 最大と返した量は、ページを外す所 ([`crate::win::Windows::note_returned`]) で覚える。

use sake_kernel32_core::memory::counters::Usage;
use sake_kernel32_core::memory::counters::calls::Counting;
use sake_kernel32_core::modules::calls::Modules;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::{Ctx, DllState};
use crate::win::handles::Object;

/// 呼び出しの文脈を、メモリの量の問いの触る所にする。
pub fn counting<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> &'a mut dyn Counting {
    ctx
}

/// 呼び出しの文脈を、モジュールの一覧の触る所にする。
pub fn modules<'a, D: DllState>(ctx: &'a mut Ctx<'_, '_, D>) -> &'a mut dyn Modules {
    ctx
}

impl<D: DllState> Counting for Ctx<'_, '_, D> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn mapped(&mut self) -> Result<u64, Halt> {
        let process = self.process();
        Ok(self.env().kernel.mapped_bytes(process)?)
    }

    fn usage(&self) -> Usage {
        self.view().own.kernel32.usage
    }
}

impl<D: DllState> Modules for Ctx<'_, '_, D> {
    fn guest(&mut self) -> Guest<'_> {
        Counting::guest(self)
    }

    fn bases(&mut self) -> Result<Vec<u32>, Halt> {
        let (win, env) = self.whole();
        win.module_bases(env)
    }
}
