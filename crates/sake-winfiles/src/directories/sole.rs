//! 性質の試験の模型が使う、今のディレクトリが根で環境変数の無い、英語の Windows のプロセス。

use sake_host::HostPath;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::names::NamePage;
use sake_winapi::guest::{Guest, Memory};

use super::Directories;

/// メモリ `memory` を持つ、今のディレクトリが根のプロセス。
pub struct SoleDirectories<'a> {
    memory: &'a mut dyn Memory,
    current: HostPath,
    environment: Environment,
}

impl<'a> SoleDirectories<'a> {
    /// メモリが `memory` のもの。
    #[must_use]
    pub fn new(memory: &'a mut dyn Memory) -> Self {
        SoleDirectories { memory, current: HostPath::new(Vec::new()), environment: Environment::default() }
    }
}

impl Directories for SoleDirectories<'_> {
    fn guest(&mut self) -> Guest<'_> {
        Guest::sole(self.memory)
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
