//! 写像の処理 ([`sake_kernel32_core::mapping`]) の触る所を、実行の文脈で与える。

use kome::BackingId;
use sake_kernel32_core::mapping::{Facts, FileFacts, New, Sections};
use sake_kernel32_core::memory::space::View;
use sake_kernel32_core::sync::SectionKey;
use sake_winapi::step::Halt;

use super::release;
use crate::end::or_limit;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::{Kernel32, needs};
use crate::win::state;
use crate::win::step::stopped;

/// 写像の関数の触る所。
#[must_use]
pub fn sections<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut dyn Sections {
    ctx
}

impl Sections for Ctx<'_, '_, Kernel32> {
    fn facts(&self, key: SectionKey) -> Option<Facts> {
        self.dll().mappings.get(key).map(|section| Facts { protect: section.protect, len: section.len, backed: section.file.is_some() })
    }

    fn file(&mut self, handle: Handle) -> Option<FileFacts> {
        let Some(Object::File(key)) = self.core().handles.get(handle) else { return None };
        let length = self.core().files.length(key)?;
        let open = self.core().files.get(key)?;
        Some(FileFacts { readable: open.readable(), writable: open.writable(), busy: open.busy(), length })
    }

    fn allot(&mut self, bytes: u32) -> Result<Option<BackingId>, Halt> {
        let process = self.process();
        Ok(self.env().create_shared(process, u64::from(bytes)).map_err(stopped)?.ok())
    }

    fn fill(&mut self, backing: BackingId, offset: u64, bytes: &[u8]) -> bool {
        self.env().write_shared(backing, offset, bytes)
    }

    fn record(&mut self, New { backing, len, protect, reserve }: New) -> Result<SectionKey, Halt> {
        let process = self.process();
        self.dll_mut().mappings.insert(backing, process, len, protect, reserve, None).map_err(stopped)
    }

    fn hold(&mut self, key: SectionKey) -> Result<(), Halt> {
        let process = self.process();
        let section = self.dll().mappings.get(key).ok_or_else(|| stopped(state("開く写像が無い")))?;
        if section.holders.contains(&process) {
            return Ok(());
        }
        let backing = section.backing;
        or_limit(self.env().kernel.retain_backing(process, backing)).map_err(stopped)?.map_err(Halt::Exhausted)?;
        self.dll_mut().mappings.get_mut(key).ok_or_else(|| stopped(state("開く写像が無い")))?.holders.insert(process);
        Ok(())
    }

    fn handles_closed(&mut self, key: SectionKey) -> Result<(), Halt> {
        match self.dll_mut().mappings.handles_closed(key).map_err(stopped)? {
            Some(unused) => release(self.env(), unused).map_err(stopped),
            None => Ok(()),
        }
    }

    fn place(&mut self, view: View, len: u32, base: u32) -> Result<Result<u32, WinError>, Halt> {
        needs::map_view(self, "MapViewOfFile", view, len, Va::new(base)).map_err(stopped)
    }

    fn unmap(&mut self, addr: u32) -> Result<Result<(), WinError>, Halt> {
        needs::unmap_view(self, addr).map_err(stopped)
    }

    fn flushes(&mut self, addr: u32, size: u32) -> bool {
        needs::view_flushes(self, Va::new(addr), size)
    }
}
