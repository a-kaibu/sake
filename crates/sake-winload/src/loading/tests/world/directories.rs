//! 模型のディレクトリと環境。

use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::names::NamePage;
use sake_winapi::guest::Guest;
use sake_winfiles::directories::Directories;

use super::World;

impl Directories for World {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    fn code_page(&self) -> CodePage {
        CodePage::Western
    }

    fn name_page(&self) -> NamePage {
        NamePage::ansi(self.code_page())
    }

    fn current_dir(&self) -> &HostPath {
        &self.current
    }

    fn environment(&self) -> &Environment {
        &self.environment
    }
}
