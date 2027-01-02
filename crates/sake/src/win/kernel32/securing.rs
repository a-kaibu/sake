//! 記述子を引き、置く関数 ([`sake_winfiles::securing`]) が、kernel32 の文脈から借りるもの。

use sake_advapi32_core::token::calls::Threads;
use sake_winapi::encoding::Encoding;
use sake_host::{HostPath, Listed, StorageError};
use sake_kernel32_core::handles::Object;
use sake_winapi::alloc::Blocks;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;
use sake_winfiles::files::Files;
use sake_winfiles::looking::{Seen, look};
use sake_winfiles::securing::Securing;

use super::{Kernel32, needs};
use crate::win::ctx::Ctx;

impl Securing for Ctx<'_, '_, Kernel32> {
    fn blocks(&mut self) -> &mut dyn Blocks {
        self
    }

    fn files(&mut self) -> &mut Files {
        &mut self.parts().1.files
    }

    fn seen(&mut self, name: Va, chars: Encoding) -> Result<Result<Seen, WinError>, Halt> {
        look(self, name, chars)
    }

    fn list(&mut self, dir: &HostPath) -> Result<Vec<Listed>, StorageError> {
        self.env().host.list(dir)
    }

    fn width(&self) -> Word {
        needs::word(self)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn elevated(&self) -> bool {
        self.core().start.elevated
    }

    fn impersonating(&self) -> bool {
        self.core().worn(self.thread()).is_some()
    }
}
