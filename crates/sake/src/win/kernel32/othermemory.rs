//! 他のプロセスのメモリの関数の処理 ([`sake_kernel32_core::memory::copy::calls`]) の触る所を、呼び出しの文脈にする。

use sake_geom::Span;
use sake_cpu::exec::Access;
use sake_kernel32_core::handles::Object;
use sake_kernel32_core::memory::copy::calls::OtherMemory;
use sake_kernel32_core::memory::space::query::Look;
use sake_mem::guest::host_len;
use sake_winapi::args::Handle;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::win::abi::{self, Guest as _};
use crate::win::ctx::Ctx;
use crate::win::kernel32::{Kernel32, needs};
use crate::win::step::stopped;

/// 呼び出しの文脈を、他のプロセスのメモリの関数の触る所にする。
pub fn other_memory<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn OtherMemory {
    ctx
}

impl OtherMemory for Ctx<'_, '_, Kernel32> {
    fn object(&self, handle: Handle) -> Option<Object> {
        self.core().handles.get(handle)
    }

    fn own_pid(&self) -> u32 {
        self.core().pid
    }

    fn runs(&self, pid: u32) -> bool {
        needs::running_processes(self).iter().any(|member| member.pid == pid)
    }

    fn look(&mut self, at: u32) -> Result<Look, Halt> {
        needs::look(self, at).map_err(stopped)
    }

    fn readable(&mut self, pages: Span<u32>) -> Result<bool, Halt> {
        needs::readable(self, Va::new(pages.start), pages.len).map_err(stopped)
    }

    fn probe(&mut self, at: Va, len: u32) -> Result<(), Halt> {
        let process = self.process();
        match abi::probe(process, self.env(), at, host_len(len), Access::Read).or_fault().map_err(stopped)? {
            Ok(()) => Ok(()),
            Err(fault) => Err(Halt::Fault(fault)),
        }
    }

    fn hold_pages(&mut self, pages: Span<u32>, hold: bool) -> bool {
        needs::hold_pages(self, Va::new(pages.start), pages.len, hold)
    }
}
