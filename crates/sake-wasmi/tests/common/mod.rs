//! wasmi の実行器の試験が共に使うメモリ: 頁ごとに書き込みを数え、見張った頁への書き込みで見張りの世代を進める平らなメモリ。

use std::collections::BTreeSet;

use sake_cpu::exec::{Bus, MemFault};
use sake_guestmem::backing::{Backing, Fast, Generation, MapId, Space, Stamp};
use sake_guestmem::{PAGE_BITS, Page};

/// 番地 `addr` の、内容の無い所の失敗。
const fn fault(addr: u32) -> MemFault {
    MemFault { addr, access: sake_cpu::exec::Access::Read, cause: sake_cpu::exec::Cause::NotPresent }
}

/// 頁ごとに書き込みを数え、見張った頁への書き込みで見張りの世代を進める平らなメモリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watched {
    pub bytes: Vec<u8>,
    writes: Vec<u64>,
    watched: BTreeSet<u32>,
    epoch: u64,
}

impl Watched {
    /// 全て 0 の `size` バイトのメモリ。
    pub fn new(size: usize) -> Watched {
        Watched { bytes: vec![0; size], writes: vec![0; size >> PAGE_BITS], watched: BTreeSet::new(), epoch: 0 }
    }

    /// 番地 `addr` からの `len` バイトの範囲。
    fn range(&self, addr: u32, len: usize) -> Result<core::ops::Range<usize>, MemFault> {
        let start = usize::try_from(addr).map_err(|_| fault(addr))?;
        let end = start.checked_add(len).filter(|end| *end <= self.bytes.len()).ok_or(fault(addr))?;
        Ok(start..end)
    }
}

impl Bus for Watched {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let range = self.range(addr, out.len())?;
        out.copy_from_slice(self.bytes.get(range).ok_or(fault(addr))?);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.load(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len())?;
        let pages = (range.start >> PAGE_BITS)..=(range.end.saturating_sub(1) >> PAGE_BITS);
        self.bytes.get_mut(range).ok_or(fault(addr))?.copy_from_slice(data);
        for page in pages {
            if let Some(count) = self.writes.get_mut(page) {
                *count = count.wrapping_add(1);
            }
            if u32::try_from(page).is_ok_and(|page| self.watched.contains(&page)) {
                self.epoch = self.epoch.wrapping_add(1);
            }
        }
        Ok(())
    }
}

impl Backing for Watched {
    fn generation(&self, page: Page) -> Generation {
        let writes = usize::try_from(page.number()).ok().and_then(|at| self.writes.get(at)).copied().unwrap_or(u64::MAX);
        Generation { map: MapId::Space(0), contents: writes }
    }

    fn mapping(&self, _: Page) -> MapId {
        MapId::Space(0)
    }

    fn space(&self) -> Space {
        Space(0, 0)
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp { map: (0, 0), contents: self.writes.iter().fold(0, |sum, count| sum.wrapping_add(*count)) })
    }

    fn watch(&mut self, page: Page) {
        if self.watched.insert(page.number()) {
            self.epoch = self.epoch.wrapping_add(1);
        }
    }

    fn unwatch(&mut self) {
        if !self.watched.is_empty() {
            self.watched.clear();
            self.epoch = self.epoch.wrapping_add(1);
        }
    }

    fn watch_epoch(&self) -> u64 {
        self.epoch
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        // 表が無いので載せる所が無い。
        sake_guestmem::backing::Filled::Any
    }

    fn protect_code(&mut self, _: Page) -> bool {
        true
    }

    fn release_code(&mut self) {}
}
