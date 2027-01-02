//! コンソールの制御の処理 ([`sake_kernel32_core::console::control`]) の触る所を、呼び出しの文脈にする。

pub use sake_kernel32_core::console::attach::{Attaching, alloc_console, attach_console, free_console};
pub use sake_kernel32_core::console::input::Records;
pub use sake_kernel32_core::console::control::{Attached, get_console_cp, get_console_output_cp, get_oem_cp, set_console_cp, set_console_ctrl_handler, set_console_output_cp};
pub use sake_kernel32_core::console::title::{Titled, get_console_title_a, get_console_title_w, set_console_title_a, set_console_title_w};
use sake_kernel32_core::console::{Console, ConsolePages, Consoles, Screen};
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、コンソールの制御の処理の触る所にする。
pub fn attached<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Attached {
    ctx
}

impl Attached for Ctx<'_, '_, Kernel32> {
    fn console(&mut self) -> &mut Console {
        &mut self.dll_mut().console
    }

    fn pages(&mut self) -> Option<&mut ConsolePages> {
        let kernel32 = self.dll_mut();
        kernel32.console.pages(&mut kernel32.consoles)
    }

    fn oem(&self) -> u32 {
        self.core().code_page.oem()
    }
}

/// 呼び出しの文脈を、コンソールの題名の処理の触る所にする。
pub fn titled<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Titled {
    ctx
}

impl Titled for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn screen(&mut self) -> Option<&mut Screen> {
        let kernel32 = self.dll_mut();
        kernel32.console.screen(&mut kernel32.consoles)
    }
}

/// 呼び出しの文脈を、コンソールの付け外しの処理の触る所にする。
pub fn attaching<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Attaching {
    ctx
}

impl Attaching for Ctx<'_, '_, Kernel32> {
    fn own(&mut self) -> (&mut Console, &mut Consoles) {
        let kernel32 = self.dll_mut();
        (&mut kernel32.console, &mut kernel32.consoles)
    }

    fn oem(&self) -> u32 {
        self.core().code_page.oem()
    }

    fn exe_path(&self) -> String {
        self.dll().process_text.exe_path.clone()
    }

    fn peer(&self, pid: u32) -> Option<Console> {
        self.view().console_of_pid(pid)
    }

    fn parent(&self) -> Option<u32> {
        Some(self.core().parent_pid)
    }
}

/// 呼び出しの文脈から、入力の記録の関数の触る所を借りる。
pub fn records<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> Records<'a> {
    let process = ctx.process();
    let (_, _, core, env) = ctx.layers();
    Records { handles: &core.handles, guest: Guest::new(env, process) }
}
