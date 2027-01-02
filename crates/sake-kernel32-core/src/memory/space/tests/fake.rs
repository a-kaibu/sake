//! 偽の kome。マッピングの置く・外す・分けるを覚え、資源が尽きる所を差し込める。

use core::ops::Range;
use crate::memory::space::Gap;
use kome::{BackingId, ProcessId, Prot, Resource};
use sake_ordered::BTreeMap;
use sake_winapi::guest::sole_process;
use sake_winapi::step::Halt;

use crate::memory::regions::Region;
use crate::memory::space::{Mapped, Mapper, broken};
use crate::memory::views::Source;

/// マッピング一つの、最後の番地・権限・実体の有無。
pub(crate) type Entry = (u32, Prot, bool);

#[derive(Default)]
pub(crate) struct Fake {
    pub(crate) mapped: BTreeMap<u32, Entry>,
    /// 残りの、実体を置ける回数。`None` は尽きない。
    pub(crate) commits: Option<u32>,
    /// プロセスのページの見せる、写像の実体と位置。
    pub(crate) faces: BTreeMap<(ProcessId, u32), Source>,
}

const fn last_of(region: Region) -> u32 {
    region.base.saturating_add(region.len.saturating_sub(1))
}

impl Fake {
    /// `at` を境にマッピングを分ける。
    fn split(&mut self, at: u32) {
        let Some((&first, &(last, prot, backed))) = self.mapped.range(..at).next_back() else { return };
        if at <= last {
            self.mapped.insert(first, (at.wrapping_sub(1), prot, backed));
            self.mapped.insert(at, (last, prot, backed));
        }
    }

    fn cut(&mut self, region: Region) -> Vec<u32> {
        self.split(region.base);
        self.split(last_of(region).wrapping_add(1));
        self.mapped.range(region.base..=last_of(region)).map(|(&first, _)| first).collect()
    }

    fn free(&self, region: Region) -> bool {
        self.mapped.range(..=last_of(region)).next_back().is_none_or(|(_, &(last, ..))| last < region.base)
    }

    fn place(&mut self, region: Region, prot: Prot, backed: bool) -> Result<(), Halt> {
        if !self.free(region) {
            return Err(Halt::Exhausted(Resource::Mappings));
        }
        self.mapped.insert(region.base, (last_of(region), prot, backed));
        Ok(())
    }

    /// 実体を置ける回数を一つ使う。残っていなければ偽。
    const fn spend(&mut self) -> bool {
        match self.commits {
            Some(0) => return false,
            Some(left) => self.commits = Some(left.wrapping_sub(1)),
            None => {}
        }
        true
    }

    /// プロセスのページの見せる、写像の実体と位置。
    pub(crate) fn face(&self, process: ProcessId, page: u32) -> Option<Source> {
        self.faces.get(&(process, page)).copied()
    }

    /// ページ `page` へ書いて、新しい実体 `backing` へ写った。
    pub(crate) fn copy(&mut self, page: u32, backing: BackingId) {
        self.faces.insert((sole_process(), page), Source { backing, offset: 0 });
    }

    /// 番地 `at` に実体がある。
    pub(crate) fn holds(&self, at: u32) -> bool {
        self.mapped.range(..=at).next_back().is_some_and(|(_, &(last, _, backed))| backed && at <= last)
    }

    /// 実体のあるページのバイト数。
    pub(crate) fn backed(&self) -> u64 {
        self.mapped.iter().filter(|(_, entry)| entry.2).map(|(&first, entry)| u64::from(entry.0.wrapping_sub(first)).saturating_add(1)).sum()
    }

    /// ページごとの実体と権限 (分け方に依らない形)。
    pub(crate) fn pages(&self) -> Vec<(u32, Option<Prot>)> {
        self.mapped
            .iter()
            .flat_map(|(&first, &(last, prot, backed))| (first..=last).step_by(0x1000).map(move |page| (page, backed.then_some(prot))))
            .collect()
    }
}

impl Mapper for Fake {
    fn find_free(&mut self, Gap { len, align, within }: Gap) -> Result<Option<u32>, Halt> {
        let end = last_of(within);
        let mut at = within.base;
        loop {
            let Some(last) = at.checked_add(len.saturating_sub(1)).filter(|last| *last <= end) else { return Ok(None) };
            match self.next(at)?.filter(|mapping| mapping.first <= last) {
                None => return Ok(Some(at)),
                Some(mapping) => {
                    let Some(next) = mapping.last.checked_add(1).and_then(|next| next.checked_next_multiple_of(align)) else { return Ok(None) };
                    at = next;
                }
            }
        }
    }

    fn next(&mut self, at: u32) -> Result<Option<Mapped>, Halt> {
        let holding = self.mapped.range(..=at).next_back().filter(|(_, entry)| entry.0 >= at);
        let found = holding.or_else(|| self.mapped.range(at..).next());
        Ok(found.map(|(&first, &(last, prot, backed))| Mapped { first, last, prot, backed }))
    }

    fn reserve(&mut self, region: Region) -> Result<Result<(), Resource>, Halt> {
        self.place(region, Prot::NONE, false).map(Ok)
    }

    fn commit(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        if !self.spend() {
            return Ok(Err(Resource::HostMemory));
        }
        self.place(region, prot, true).map(Ok)
    }

    fn unmap(&mut self, region: Region) -> Result<(), Halt> {
        for first in self.cut(region) {
            self.mapped.remove(&first);
        }
        self.faces.retain(|&(process, page), _| process != sole_process() || !region.contains(page));
        Ok(())
    }

    fn give_back(&mut self, region: Region) -> Result<(), Halt> {
        self.unmap(region)
    }

    fn protect(&mut self, region: Region, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        for first in self.cut(region) {
            if let Some(entry) = self.mapped.get_mut(&first) {
                entry.1 = prot;
            }
        }
        Ok(Ok(()))
    }

    fn show(&mut self, process: ProcessId, region: Region, source: Source, prot: Prot) -> Result<Result<(), Resource>, Halt> {
        if !self.spend() {
            return Ok(Err(Resource::HostMemory));
        }
        if process == sole_process() {
            self.place(region, prot, true)?;
        }
        for (page, offset) in (region.base..=last_of(region)).zip(source.offset..).step_by(0x1000) {
            self.faces.insert((process, page), Source { offset, ..source });
        }
        Ok(Ok(()))
    }

    fn uncover(&mut self, process: ProcessId, region: Region) -> Result<(), Halt> {
        if process == sole_process() {
            return self.unmap(region);
        }
        self.faces.retain(|&(owner, page), _| owner != process || !region.contains(page));
        Ok(())
    }

    fn shown(&mut self, page: u32) -> Result<Option<BackingId>, Halt> {
        let mapping = self.next(page)?.filter(|mapping| mapping.first <= page).ok_or(broken("見え方の中に穴がある"))?;
        Ok(self.face(sole_process(), page).filter(|_| mapping.backed).map(|source| source.backing))
    }

    fn unwritten(&mut self, Range { end, .. }: Range<u32>) -> (bool, u32) {
        (false, end)
    }
}
