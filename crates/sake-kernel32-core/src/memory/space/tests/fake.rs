//! 偽の kome。マッピングの置く・外す・分けるを覚え、資源が尽きる所を差し込める。

use kome::{Prot, Resource};
use sake_ordered::BTreeMap;
use sake_winapi::step::Halt;

use crate::memory::regions::Region;
use crate::memory::space::{Mapped, Mapper};

/// マッピング一つの、最後の番地・権限・実体の有無。
pub(crate) type Entry = (u32, Prot, bool);

#[derive(Default)]
pub(crate) struct Fake {
    pub(crate) mapped: BTreeMap<u32, Entry>,
    /// 残りの、実体を置ける回数。`None` は尽きない。
    pub(crate) commits: Option<u32>,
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
    fn find_free(&mut self, len: u32, align: u32, within: Region) -> Result<Option<u32>, Halt> {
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
        match self.commits {
            Some(0) => return Ok(Err(Resource::HostMemory)),
            Some(left) => self.commits = Some(left.wrapping_sub(1)),
            None => {}
        }
        self.place(region, prot, true).map(Ok)
    }

    fn unmap(&mut self, region: Region) -> Result<(), Halt> {
        for first in self.cut(region) {
            self.mapped.remove(&first);
        }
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

    fn unwritten(&mut self, _at: u32, end: u32) -> (bool, u32) {
        (false, end)
    }
}
