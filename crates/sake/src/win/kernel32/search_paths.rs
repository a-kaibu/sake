//! 名前を所の並びから探す処理 ([`sake_winfiles::searchpath`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::step::Halt;
pub use sake_winfiles::searchpath::{SearchPaths, find, need_current_directory_for_exe_path_a, need_current_directory_for_exe_path_w, search_path_a, search_path_w, standard_dirs, system_dirs};

use crate::host::HostPath;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::look::kind_of;
use crate::win::kernel32::path::Ending;

/// 呼び出しの文脈を、名前を探す処理の触る所にする。
pub fn search_paths<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn SearchPaths {
    ctx
}

impl SearchPaths for Ctx<'_, '_, Kernel32> {
    fn exe_path(&self) -> &[u8] {
        &self.dll().process_text.exe_ansi
    }

    fn present(&mut self, path: &HostPath, ending: Ending) -> Result<bool, Halt> {
        Ok(kind_of(self, path, ending)?.is_ok())
    }

    fn system_dll(&self, path: &HostPath) -> bool {
        sake_winload::known::placed(path)
    }
}
