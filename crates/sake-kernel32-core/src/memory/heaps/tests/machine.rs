//! 偽の kome と偽のメモリを持つプロセス。

use core::ops::Range;
use crate::memory::space::Gap;
use kome::{BackingId, ProcessId, Prot, Resource};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Access, Cause, MemFault, Memory, Va};
use sake_winapi::step::Halt;

use sake_mem::guest::host_len;

use crate::memory::regions::Region;
use crate::memory::space::tests::fake::Fake;
use crate::memory::space::{Mapped, Mapper};
use crate::memory::views::Source;

const PAGE: u32 = 0x1000;

#[derive(Default)]
pub(super) struct Machine {
    pub(super) kernel: Fake,
    pages: BTreeMap<u32, Vec<u8>>,
}

impl Machine {
    /// `len` バイトをページごとに分けて `each` に渡す。確定していないページに触れれば障害。
    fn over(&mut self, at: Va, len: usize, access: Access, mut each: impl FnMut(&mut [u8], usize)) -> Result<(), Halt> {
        let (mut next, mut done) = (at.get(), 0);
        while done < len {
            if !self.kernel.holds(next) {
                return Err(Halt::Fault(MemFault { addr: next, access, cause: Cause::NotPresent }));
            }
            let into = next % PAGE;
            let part = len.saturating_sub(done).min(host_len(PAGE.saturating_sub(into)));
            let page = self.pages.entry(next / PAGE).or_insert_with(|| vec![0; host_len(PAGE)]);
            each(page.get_mut(host_len(into)..).and_then(|rest| rest.get_mut(..part)).unwrap(), done);
            done = done.saturating_add(part);
            next = next.wrapping_add(PAGE.saturating_sub(into));
        }
        Ok(())
    }

    /// 返したページの中身は忘れる (次に置くページは 0)。
    fn forget(&mut self, region: Region) {
        let gone: Vec<u32> = self.pages.range(region.base / PAGE..region.clamped_end() / PAGE).map(|(&at, _)| at).collect();
        for at in gone {
            self.pages.remove(&at);
        }
    }
}

impl Memory for Machine {
    fn load(&mut self, _process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.over(at, into.len(), Access::Read, |page, done| into[done..done.saturating_add(page.len())].copy_from_slice(page))
    }

    fn store(&mut self, _process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.over(at, bytes.len(), Access::Write, |page, done| page.copy_from_slice(&bytes[done..done.saturating_add(page.len())]))
    }

    fn writable(&mut self, _process: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.over(at, len, Access::Write, |_, _| {})
    }
}

impl Mapper for Machine {
    fn find_free(&mut self, gap: Gap) -> Result<Option<u32>, Halt> {
        self.kernel.find_free(gap)
    }

    fn next(&mut self, at: u32) -> Result<Option<Mapped>, Halt> {
        self.kernel.next(at)
    }

    fn reserve(&mut self, region: Region) -> Result<Result<(), Resource>, Halt> {
        self.kernel.reserve(region)
    }

    fn commit(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        self.kernel.commit(region, prot)
    }

    fn unmap(&mut self, region: Region) -> Result<(), Halt> {
        self.forget(region);
        self.kernel.unmap(region)
    }

    fn give_back(&mut self, region: Region) -> Result<(), Halt> {
        self.forget(region);
        self.kernel.give_back(region)
    }

    fn protect(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        self.kernel.protect(region, prot)
    }

    fn show(&mut self, process: ProcessId, region: Region, source: Source, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        self.kernel.show(process, region, source, prot)
    }

    fn uncover(&mut self, process: ProcessId, region: Region) -> Result<(), Halt> {
        self.kernel.uncover(process, region)
    }

    fn shown(&mut self, page: u32) -> Result<Option<BackingId>, Halt> {
        self.kernel.shown(page)
    }

    fn unwritten(&mut self, pages: Range<u32>) -> (bool, u32) {
        self.kernel.unwritten(pages)
    }
}
