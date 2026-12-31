//! プロセスとモジュールの一覧の写しを読む処理 ([`sake_kernel32_core::process::toolhelp::calls`]) の触る所を、呼び出しの
//! 文脈にする。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::process::toolhelp::Snapshots;
use sake_kernel32_core::process::toolhelp::calls::Walking;
use sake_winapi::args::Handle;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、写しを読む処理の触る所にする。
pub fn walking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Walking {
    ctx
}

impl Walking for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn held(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn snapshots(&mut self) -> &mut Snapshots {
        &mut self.dll_mut().snapshots
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn pid(&self) -> u32 {
        self.core().pid
    }
}
