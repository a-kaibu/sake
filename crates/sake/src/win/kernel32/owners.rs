//! プロセスとスレッドの設定の処理 ([`sake_kernel32_core::thread::settings::calls`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::Object;
use sake_kernel32_core::thread::settings::calls::Owners;
use sake_kernel32_core::thread::settings::{Habits, Settings};
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs::{self, id_of};
use crate::win::step::stopped;

/// 呼び出しの文脈を、設定の関数の触る所にする。
pub fn owners<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Owners {
    ctx
}

impl Owners for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn elevated(&self) -> bool {
        self.core().start.elevated
    }

    fn settings(&mut self) -> &mut Settings {
        &mut self.dll_mut().settings
    }

    fn caller(&self) -> Result<u32, Halt> {
        id_of(self, self.thread()).map_err(stopped)
    }

    fn habits(&mut self, id: u32) -> Option<&mut Habits> {
        needs::records_mut(self).habits(id)
    }

    fn set_boosts_disabled(&mut self, disabled: bool) {
        needs::records_mut(self).set_boosts_disabled(disabled);
    }

    fn stack_span(&mut self) -> Result<(u32, u32), Halt> {
        needs::stack_span(self).map_err(stopped)
    }
}
