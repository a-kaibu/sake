//! 名前を調べる処理 ([`sake_winfiles::looking`]) の触る所を、実行の文脈で与える。

use sake_host::{Create, OpenHow, StorageError};
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::pipe::naming as pipes;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;
use sake_winfiles::files::Files;
use sake_winfiles::looking::Looking;
use sake_winfiles::looking::stating::Stating;

use crate::host::HostPath;
use crate::win::ctx::{Ctx, DllState};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::stat::file_time;

/// 名前を調べる関数の触る所。
#[must_use]
pub fn looking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Looking {
    ctx
}

impl Looking for Ctx<'_, '_, Kernel32> {
    fn pipe_attributes(&mut self, name: Va, chars: Chars) -> Result<Option<Result<u32, WinError>>, Halt> {
        pipes::open::look(self, name, chars)
    }
}

/// 属性と長さと時刻を調べる関数の触る所。
#[must_use]
pub fn stating_view<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Stating {
    ctx
}

impl<D: DllState> Stating for Ctx<'_, '_, D> {
    fn table(&mut self) -> &mut Files {
        &mut self.parts().1.files
    }

    fn clock(&mut self) -> u64 {
        file_time(&mut self.base())
    }

    fn stored_length(&mut self, path: &HostPath) -> Result<u64, StorageError> {
        let opened = self.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false })?;
        self.env().host.close(opened.file);
        Ok(opened.len)
    }
}
