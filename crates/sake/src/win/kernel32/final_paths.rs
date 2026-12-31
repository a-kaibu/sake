//! ディスクの上の名前の処理 ([`sake_winfiles::finalpath`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::handles::Object;
use sake_winapi::args::Handle;
use sake_winfiles::files::Files;
use sake_winfiles::finalpath::FinalPaths;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、ディスクの上の名前の処理の触る所にする。
pub fn final_paths<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn FinalPaths {
    ctx
}

impl FinalPaths for Ctx<'_, '_, Kernel32> {
    fn opened(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn open_files(&self) -> &Files {
        &self.core().files
    }
}
