//! ディレクトリの名前を読む処理 ([`sake_winfiles::directories`]) の触る所を、呼び出しの文脈にする。

use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
pub use sake_winfiles::directories::{
    Directories, Out, full_name, full_units, get_current_directory_a, get_current_directory_w, get_full_path_name_a, get_full_path_name_w, get_system_directory_a, get_system_directory_w, get_system_wow64_directory_a, get_system_wow64_directory_w, get_temp_path_a, get_temp_path_w, get_temp_path2_a, get_temp_path2_w, get_windows_directory_a, get_windows_directory_w, write_name,
};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;
use sake_kernel32_core::files::names::NamePage;

use crate::host::HostPath;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::Kernel32;

/// 呼び出しの文脈を、ディレクトリの名前の処理の触る所にする。
pub fn directories<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Directories {
    ctx
}

impl<D: DllState> Directories for Ctx<'_, '_, D> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn ansi_path_name(&mut self, name: Va, limit: usize) -> Result<Option<sake_winapi::guest::Short<u8>>, Halt> {
        let process = self.process();
        crate::win::abi::read_short_c_string(process, self.env(), name, limit).map_err(crate::win::step::touched)
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn name_page(&self) -> NamePage {
        NamePage { region: self.core().code_page, kind: self.view().own.kernel32.name_kind }
    }

    fn current_dir(&self) -> &HostPath {
        &self.view().own.kernel32.current_dir
    }

    fn environment(&self) -> &Environment {
        &self.view().own.kernel32.environment
    }
}
