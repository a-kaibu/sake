//! ファイルの位置と長さの関数 ([`sake_winfiles::seek`]) の触る所を、実行の文脈で与える。

use sake_kernel32_core::sync::EndKey;
use sake_winapi::guest::Guest;
use sake_winfiles::seek::Seeking;

use crate::svc::files::Files;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::pipe::later::Signal as _;
use crate::win::step::{Halt, stopped};

/// 位置と長さの関数の触る所。
#[must_use]
pub fn seeking<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Seeking {
    ctx
}

impl Seeking for Ctx<'_, '_, Kernel32> {
    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn files(&mut self) -> &mut Files {
        &mut self.parts().1.files
    }

    fn pipe_busy(&self, end: EndKey) -> bool {
        self.dll().pipes.busy(end)
    }

    fn pipe_extent(&self, end: EndKey) -> Option<(u64, Result<u64, WinError>)> {
        self.dll().pipes.extent(end)
    }

    fn pipe_seek(&mut self, end: EndKey, position: u64) {
        self.dll_mut().pipes.seek(end, position);
    }

    fn pipe_sized(&mut self, end: EndKey) -> Result<(), Halt> {
        match self.dll().pipes.lamp(end) {
            Some(lamp) => lamp.set(self.env(), 1).map_err(stopped),
            None => Ok(()),
        }
    }

    fn null_position(&mut self) -> &mut u64 {
        &mut self.dll_mut().null_position
    }
}
