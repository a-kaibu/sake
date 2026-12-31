//! ハンドルの旗とセッションの処理の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::information::HandleFlags;
use sake_kernel32_core::sessions::calls::Running;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};

/// 呼び出しの文脈を、ハンドルの旗の触る所にする。
pub fn handle_flags<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn HandleFlags {
    ctx
}

/// 呼び出しの文脈を、セッションの問いの触る所にする。
pub fn running<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Running {
    ctx
}

impl HandleFlags for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn inherited(&self, handle: Handle) -> Option<bool> {
        self.core().handles.inherited(handle)
    }

    fn set_inherited(&mut self, handle: Handle, inherit: bool) {
        self.parts().1.handles.set_inherited(handle, inherit);
    }
}

impl Running for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        HandleFlags::guest(self)
    }

    fn running(&self) -> Vec<u32> {
        needs::running_processes(self).iter().map(|member| member.pid).collect()
    }
}
