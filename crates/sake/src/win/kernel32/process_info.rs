//! プロセスの名前と起動の情報の処理 ([`sake_kernel32_core::process::info`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::encoding::Encoding;
use sake_winapi::guest::Short;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::process::info::{CommandLines, ProcessFacts, TablePath};
use sake_kernel32_core::process::Startup;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Hinstance;
use sake_winapi::guest::Guest;

use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::process::{Started, USE_STD_HANDLES};

/// 呼び出しの文脈を、プロセスの名前の処理の触る所にする。
pub fn process_facts<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn ProcessFacts {
    ctx
}

impl ProcessFacts for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn command_lines(&self) -> CommandLines {
        let text = &self.dll().process_text;
        CommandLines { narrow: text.command_line, wide: text.command_line_wide }
    }

    fn image_path(&self, module: Hinstance) -> Option<Short<u8>> {
        self.view().module_path(module.0).map(Short::from_slice)
    }

    fn table_path(&self, module: Hinstance) -> TablePath<'_> {
        self.view().present().path(module)
    }

    fn image_base(&self) -> u32 {
        self.core().image_base
    }

    fn exe_path(&self) -> &str {
        &self.dll().process_text.exe_path
    }

    fn code_page(&self) -> CodePage {
        self.core().code_page
    }

    fn startup(&self, width: Encoding) -> Startup {
        let text = &self.dll().process_text;
        let (desktop, title) = match width {
            Encoding::Ansi => (text.desktop, text.title),
            Encoding::Wide => (text.desktop_wide, text.title_wide),
        };
        let [input, output, error] = self.dll().std_handles;
        let Started { flags, show } = self.dll().started.absent(Absent::Unset, Started { flags: USE_STD_HANDLES, show: 0 });
        Startup { desktop, title, input: input.0, output: output.0, error: error.0, flags, show }
    }
}
