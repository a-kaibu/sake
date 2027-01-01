//! 仮想メモリの関数の処理 ([`sake_kernel32_core::memory::space::entry`]) の触る所を、呼び出しの文脈にする。

use sake_winapi::portable::ByteSize;
use sake_kernel32_core::memory::space::calls::{Asked, Unprotected};
use sake_kernel32_core::memory::space::entry::VirtualMemory;
use sake_kernel32_core::memory::space::query::BasicInfo;
use sake_winapi::args::{DataLength, Number, Protection};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 呼び出しの文脈を、仮想メモリの関数の触る所にする。
pub fn spaces<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn VirtualMemory {
    ctx
}

impl VirtualMemory for Ctx<'_, '_, Kernel32> {
    fn alloc(&mut self, asked: Asked) -> Result<Result<u32, WinError>, Halt> {
        needs::virtual_alloc(self, Va::new(asked.addr), DataLength(asked.size), Number(asked.kind), Protection(asked.protect)).map_err(stopped)
    }

    fn free(&mut self, addr: Va, size: ByteSize, kind: Number) -> Result<Result<(), WinError>, Halt> {
        needs::virtual_free(self, addr, DataLength(size.0), kind).map_err(stopped)
    }

    fn query(&mut self, addr: u32) -> Result<Result<BasicInfo, WinError>, Halt> {
        needs::virtual_query(self, addr).map_err(stopped)
    }

    fn protect(&mut self, addr: Va, size: ByteSize, protect: Protection) -> Result<Result<u32, Unprotected>, Halt> {
        needs::virtual_protect(self, addr, DataLength(size.0), protect).map_err(stopped)
    }

    fn guest(&mut self) -> Guest<'_> {
        let process = self.process();
        Guest::new(self.env(), process)
    }
}
