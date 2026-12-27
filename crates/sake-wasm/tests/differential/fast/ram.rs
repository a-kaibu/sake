//! 速い経路の表を持つメモリ。

use sake_ordered::BTreeSet;
use sake_cpu::exec::{Bus, MemFault};
use sake_guestmem::tlb::TLB_NEVER;
use sake_guestmem::tlb::TLB_SLOTS;
use sake_guestmem::backing::Backing;
use sake_guestmem::backing::Fast;
use sake_guestmem::backing::FastTable;
use sake_guestmem::backing::Filled;
use sake_guestmem::backing::Generation;
use sake_guestmem::PAGE_BITS;
use sake_guestmem::backing::Space;
use sake_guestmem::backing::Stamp;
use sake_guestmem::region::{BlockRegion, Region};
use crate::harness::{CODE, DATA, Ram};
use super::{END, fast_length, pages};

/// 試験の表: 項目ごとに読み出しの頁・書き込みの頁・位置の差と、変更の番号 (項目を書き換えられる形で
/// 貸すたびに進む) と、全ての項目を写した回数。
pub(super) struct Table(pub(super) Vec<[u32; 3]>, pub(super) u64, pub(super) std::cell::Cell<u32>);

impl Table {
    pub(super) fn entries_mut(&mut self) -> &mut Vec<[u32; 3]> {
        self.1 = self.1.wrapping_add(1);
        &mut self.0
    }
}

impl FastTable for Table {
    fn slots(&self) -> u32 {
        u32::try_from(self.0.len()).unwrap()
    }

    fn host_addr(&self) -> usize {
        self.0.as_ptr().addr()
    }

    fn epoch(&self) -> u64 {
        self.1
    }

    fn copy_to(&self, out: &mut [u8]) -> bool {
        self.2.set(self.2.get().checked_add(1).unwrap());
        let words: Vec<u8> = self.0.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        if words.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&words);
        true
    }

    fn copy_entry(&self, slot: u32, out: &mut [u8]) -> bool {
        let Some(entry) = self.0.get(usize::try_from(slot).unwrap()) else { return false };
        for (word, chunk) in entry.iter().zip(out.as_chunks_mut::<4>().0) {
            *chunk = word.to_le_bytes();
        }
        true
    }
}

/// 内容を実行器の領域に置いた試験のメモリ。領域が本物で、`ram` の内容はアクセスのたびに触れる頁を
/// 領域から写して使う (書き込みなら写し戻す)。
pub(super) struct FastRam {
    pub(super) ram: Ram,
    pub(super) region: sake_wasmi::WasmiRegion,
    pub(super) kept: Kept,
    /// 遅い経路へ来た 1・2・4 バイトの読み書きの数と、そのうちの書き込みの数。
    pub(super) words: u64,
    pub(super) stores: u64,
}

/// 同じメモリの識別の次の場合へ持ち越す表と、翻訳したコードの頁 (実体の頁の番号)。統括は同じ
/// 識別のブロックを使い直すので、本物のメモリと同じく、その頁の保護も残す。
pub(super) struct Kept {
    pub(super) table: Table,
    pub(super) protected: BTreeSet<u32>,
}

impl Kept {
    pub(super) fn new() -> Kept {
        Kept { table: Table(vec![[TLB_NEVER; 3]; usize::try_from(TLB_SLOTS).unwrap()], 0, std::cell::Cell::new(0)), protected: BTreeSet::new() }
    }
}

impl FastRam {
    pub(super) fn new(ram: Ram, mut region: sake_wasmi::WasmiRegion, kept: Kept) -> FastRam {
        region.reserve(u64::try_from(ram.bytes.len()).unwrap()).unwrap();
        assert!(region.write(0, &ram.bytes));
        FastRam { ram, region, kept, words: 0, stores: 0 }
    }

    /// 頁 `page` に見えている実体の頁。
    pub(super) fn physical(&self, page: u32) -> u32 {
        match self.ram.alias {
            Some(alias) if alias.page >> PAGE_BITS == page => alias.of >> PAGE_BITS,
            Some(_) | None => page,
        }
    }

    /// 実体の頁 `page` の、領域 (と `ram.bytes`) の中の位置。メモリの外なら `None`。
    pub(super) fn position(page: u32) -> Option<usize> {
        ((CODE >> PAGE_BITS)..(END >> PAGE_BITS)).contains(&page).then(|| usize::try_from((page << PAGE_BITS).checked_sub(CODE).unwrap()).unwrap())
    }

    /// 触れる頁を領域から `ram` へ写す。
    pub(super) fn pull(&mut self, addr: u32, len: usize) {
        for page in pages(addr, len) {
            if let Some(at) = Self::position(self.physical(page)) {
                assert!(self.region.read(u64::try_from(at).unwrap(), &mut self.ram.bytes[at..at.checked_add(4096).unwrap()]));
            }
        }
    }

    /// 触れる頁を `ram` から領域へ写す。
    pub(super) fn push(&mut self, addr: u32, len: usize) {
        for page in pages(addr, len) {
            if let Some(at) = Self::position(self.physical(page)) {
                assert!(self.region.write(u64::try_from(at).unwrap(), &self.ram.bytes[at..at.checked_add(4096).unwrap()]));
            }
        }
    }

    /// 全ての内容を領域から `ram` へ写した、試験のメモリと、持ち越すもの。
    pub(super) fn finish(mut self) -> (Ram, Kept) {
        let len = self.ram.bytes.len();
        assert!(self.region.read(0, &mut self.ram.bytes[..len]));
        (self.ram, self.kept)
    }

    pub(super) fn count(&mut self, len: usize) {
        if fast_length(len) {
            self.words = self.words.checked_add(1).unwrap();
        }
    }
}

impl Bus for FastRam {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.count(out.len());
        self.pull(addr, out.len());
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.pull(addr, out.len());
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.count(data.len());
        self.stores = self.stores.checked_add(1).unwrap();
        self.pull(addr, data.len());
        let stored = self.ram.store(addr, data);
        self.push(addr, data.len());
        stored
    }
}

impl Backing for FastRam {
    fn generation(&self, page: sake_guestmem::Page) -> Generation {
        self.ram.generation(page)
    }

    fn mapping(&self, page: sake_guestmem::Page) -> sake_guestmem::backing::MapId {
        self.ram.mapping(page)
    }

    fn space(&self) -> Space {
        self.ram.space()
    }

    fn stamp(&self) -> Option<Stamp> {
        self.ram.stamp()
    }

    fn watch(&mut self, page: sake_guestmem::Page) {
        self.ram.watch(page);
    }

    fn unwatch(&mut self) {
        self.ram.unwatch();
    }

    fn watch_epoch(&self) -> u64 {
        self.ram.watch_epoch()
    }

    fn fast(&self) -> Option<Fast<'_>> {
        Some(Fast { table: &self.kept.table, region: self.region.base() })
    }

    fn missed(&mut self, addr: u32, write: bool) -> Filled {
        let page = addr >> PAGE_BITS;
        let physical = self.physical(page);
        let slot = page & (TLB_SLOTS - 1);
        let Some(at) = Self::position(physical) else { return Filled::Only(slot) };
        let tag = page << PAGE_BITS;
        let addend = u32::try_from(at).unwrap().wrapping_sub(tag);
        let writable = (page >= DATA >> PAGE_BITS || self.ram.code_writable) && !self.kept.protected.contains(&physical);
        let entry = &mut self.kept.table.entries_mut()[usize::try_from(slot).unwrap()];
        if write {
            if writable {
                *entry = [tag, tag, addend];
            }
        } else if entry[0] != tag {
            *entry = [tag, TLB_NEVER, addend];
        }
        Filled::Only(slot)
    }

    fn protect_code(&mut self, page: sake_guestmem::Page) -> bool {
        let physical = self.physical(page.number());
        self.kept.protected.insert(physical);
        // 項目を書き換えうるので、変更の番号を進める。
        self.kept.table.entries_mut();
        for index in 0..self.kept.table.0.len() {
            let write = self.kept.table.0[index][1];
            if write != TLB_NEVER && self.physical(write >> PAGE_BITS) == physical {
                self.kept.table.0[index][1] = TLB_NEVER;
            }
        }
        true
    }

    fn release_code(&mut self) {
        self.kept.protected.clear();
    }
}
