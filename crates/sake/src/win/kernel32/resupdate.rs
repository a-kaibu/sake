//! 資源の書き換え ([`sake_winfiles::resupdate`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::step::Halt;
pub use sake_winfiles::resupdate::rewriting::Rewriting;
pub use sake_winfiles::resupdate::{Update, Updates, Updating};

use crate::host::FoldedPath;
use crate::text::Wide;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;
use crate::win::step::stopped;

/// 呼び出しの文脈を、資源の変更の触る所にする。
pub fn updating<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Updating {
    ctx
}

/// 呼び出しの文脈を、資源の書き直しの触る所にする。
pub fn rewriting<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Rewriting {
    ctx
}

impl Updating for Ctx<'_, '_, Kernel32> {
    fn updates(&mut self) -> &mut Updates {
        &mut self.dll_mut().updates
    }
}

impl Rewriting for Ctx<'_, '_, Kernel32> {
    fn handle_block(&mut self) -> Result<Option<u32>, Halt> {
        self.heap_alloc(4).map_err(stopped)
    }

    fn return_block(&mut self, handle: u32) -> Result<(), Halt> {
        self.heap_return(handle, "資源の書き換えのハンドル").map_err(stopped)
    }

    fn running(&self, path: &FoldedPath) -> bool {
        let mut paths = vec![self.dll().process_text.exe_units()];
        for module in needs::modules(self).iter() {
            paths.push(module.path.encode_utf16().collect());
        }
        let current = &self.dll().current_dir;
        paths.into_iter().any(|units| sake_winfiles::path::resolve_wide(&Wide::new(units), current).is_ok_and(|loaded| loaded.folded() == *path))
    }
}
