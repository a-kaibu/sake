//! 64 ビットの統括の試験のメモリ: 頁の対応 (別名と、実行の合間の変更)・権限・世代・見張り・速い経路の表を持ち、内容は実行器の領域に置く。

use std::collections::BTreeSet;

use sake_guestmem::backing::{Backing, Fast, FastTable, Filled, Generation, MapId, Space, Stamp};
use sake_guestmem::region::{BlockRegion, Region};
use sake_guestmem::tlb::TLB_SLOTS;
use sake_guestmem::{PAGE_BITS, WidePage};
use sake_harness::wide::CODE;
use sake_isa::{Access, Addr64, Bus, Cause, MemFault};
use sake_wasmi::WasmiRegion;

pub(super) const PAGE: u64 = 1 << PAGE_BITS;
/// 仮想の頁の数 (CODE から: 命令、データ 4 頁、読むだけ、別名の窓、対応の無い頁)。
pub(super) const PAGES: usize = 8;
/// 別名の窓の頁 (初めは命令の頁の別名)。
pub(super) const WINDOW: u64 = CODE + 6 * PAGE;
/// 表のどの頁とも等しくない印。
const NEVER: u64 = 1;

/// 試験の速い経路の表: 項目ごとに読み出しの頁・書き込みの頁・位置の差と、変更の番号。
#[derive(Clone)]
struct Table {
    entries: Vec<[u64; 3]>,
    epoch: u64,
}

impl FastTable for Table {
    fn slots(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap()
    }

    fn host_addr(&self) -> usize {
        self.entries.as_ptr().addr()
    }

    fn epoch(&self) -> u64 {
        self.epoch
    }

    fn copy_to(&self, out: &mut [u8]) -> bool {
        let bytes: Vec<u8> = self.entries.iter().flatten().flat_map(|word| word.to_le_bytes()).collect();
        if bytes.len() != out.len() {
            return false;
        }
        out.copy_from_slice(&bytes);
        true
    }

    fn copy_entry(&self, slot: u32, out: &mut [u8]) -> bool {
        let Some(entry) = self.entries.get(usize::try_from(slot).unwrap()) else { return false };
        for (word, chunk) in entry.iter().zip(out.as_chunks_mut::<8>().0) {
            *chunk = word.to_le_bytes();
        }
        true
    }
}

/// 頁の対応と権限を持つメモリ。内容は `region` に置く。
pub(super) struct Paged<R> {
    region: R,
    /// 仮想の頁ごとの、実体の頁と、書けるか。
    map: [Option<(u64, bool)>; PAGES],
    map_epoch: u64,
    /// 実体の頁ごとの世代。
    generations: [u64; PAGES],
    watched: BTreeSet<WidePage>,
    watch_epoch: u64,
    /// 表 (`None` なら全てのアクセスが遅い経路を通る)。
    table: Option<Table>,
    /// 命令の頁にした実体の頁。
    protected: BTreeSet<u64>,
    /// 遅い経路へ来た読み書きの数。
    pub(super) slow: u64,
}

/// 番地 `addr` の仮想の頁の番号。
fn page_of(addr: Addr64) -> Option<usize> {
    addr.get().checked_sub(CODE).and_then(|at| usize::try_from(at / PAGE).ok()).filter(|page| *page < PAGES)
}

impl<R: Region> Paged<R> {
    /// 内容が `bytes` の、命令の頁へ書けるかが `rewrite` のメモリ。
    pub(super) fn new(mut region: R, bytes: &[u8], rewrite: bool, fast: bool) -> Paged<R> {
        region.reserve(u64::try_from(PAGES).unwrap().strict_mul(PAGE)).unwrap();
        assert!(region.write(0, bytes));
        let table = fast.then(|| Table { entries: vec![[NEVER; 3]; usize::try_from(TLB_SLOTS).unwrap()], epoch: 0 });
        let map = [Some((0, rewrite)), Some((1, true)), Some((2, true)), Some((3, true)), Some((4, true)), Some((5, false)), Some((0, rewrite)), None];
        Paged { region, map, map_epoch: 0, generations: [0; PAGES], watched: BTreeSet::new(), watch_epoch: 0, table, protected: BTreeSet::new(), slow: 0 }
    }

    fn mapped(&self, addr: Addr64) -> Option<(u64, bool)> {
        self.map[page_of(addr)?]
    }

    /// 仮想の頁 `page` の対応を変える (古い対応の表の項目は消える)。
    pub(super) fn remap(&mut self, page: usize, to: Option<(u64, bool)>) {
        self.map[page] = to;
        self.map_epoch = self.map_epoch.strict_add(1);
        if let Some(table) = &mut self.table {
            table.entries.fill([NEVER; 3]);
            table.epoch = table.epoch.strict_add(1);
        }
    }

    /// 内容の全て。
    pub(super) fn contents(&self) -> Vec<u8> {
        let mut bytes = vec![0; PAGES * 0x1000];
        assert!(self.region.read(0, &mut bytes));
        bytes
    }

    /// `addr` からのバイトごとの、領域の中の位置。
    fn places(&self, addr: Addr64, len: usize, access: Access) -> Result<Vec<u64>, MemFault<Addr64>> {
        (0..u64::try_from(len).unwrap())
            .map(|distance| {
                let addr = addr.wrapping_add(distance);
                let (physical, writable) = self.mapped(addr).ok_or(MemFault { addr, access, cause: Cause::NotPresent })?;
                if access == Access::Write && !writable {
                    return Err(MemFault { addr, access, cause: Cause::Protection });
                }
                Ok(physical.strict_mul(PAGE).strict_add(addr.get() % PAGE))
            })
            .collect()
    }

    fn read(&self, addr: Addr64, out: &mut [u8], access: Access) -> Result<(), MemFault<Addr64>> {
        for (at, byte) in self.places(addr, out.len(), access)?.into_iter().zip(out) {
            assert!(self.region.read(at, core::slice::from_mut(byte)));
        }
        Ok(())
    }
}

impl<R: Region> Bus<Addr64> for Paged<R> {
    fn load(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.slow = self.slow.strict_add(1);
        self.read(addr, out, Access::Read)
    }

    fn fetch(&mut self, addr: Addr64, out: &mut [u8]) -> Result<(), MemFault<Addr64>> {
        self.read(addr, out, Access::Execute)
    }

    fn store(&mut self, addr: Addr64, data: &[u8]) -> Result<(), MemFault<Addr64>> {
        self.slow = self.slow.strict_add(1);
        let places = self.places(addr, data.len(), Access::Write)?;
        let touched: BTreeSet<u64> = places.iter().map(|at| at / PAGE).collect();
        for physical in &touched {
            self.generations[usize::try_from(*physical).unwrap()] = self.generations[usize::try_from(*physical).unwrap()].strict_add(1);
        }
        let watched = |page: &WidePage| self.mapped(page.start()).is_some_and(|(physical, _)| touched.contains(&physical));
        if self.watched.iter().any(watched) {
            self.watch_epoch = self.watch_epoch.strict_add(1);
        }
        for (at, byte) in places.into_iter().zip(data) {
            assert!(self.region.write(at, core::slice::from_ref(byte)));
        }
        Ok(())
    }
}

impl Backing<Addr64, WidePage> for Paged<WasmiRegion> {
    fn generation(&self, page: WidePage) -> Generation {
        let physical = self.mapped(page.start()).map(|(physical, _)| usize::try_from(physical).unwrap());
        Generation { map: self.mapping(page), contents: physical.map_or(0, |physical| self.generations[physical]) }
    }

    fn mapping(&self, page: WidePage) -> MapId {
        match self.mapped(page.start()) {
            Some((physical, writable)) => MapId::Page { backing: 0, offset: physical.strict_mul(PAGE), prot: if writable { 7 } else { 5 } },
            None => MapId::Space(0),
        }
    }

    fn space(&self) -> Space {
        Space(1, 0)
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp { map: (self.map_epoch, 0), contents: self.generations.iter().sum() })
    }

    fn watch(&mut self, page: WidePage) {
        if self.watched.insert(page) {
            self.watch_epoch = self.watch_epoch.strict_add(1);
        }
    }

    fn unwatch(&mut self) {
        if !self.watched.is_empty() {
            self.watched.clear();
            self.watch_epoch = self.watch_epoch.strict_add(1);
        }
    }

    fn watch_epoch(&self) -> u64 {
        self.watch_epoch
    }

    fn fast(&self) -> Option<Fast<'_>> {
        self.table.as_ref().map(|table| Fast { table, region: self.region.base() })
    }

    fn missed(&mut self, addr: Addr64, write: bool) -> Filled {
        let mapped = self.mapped(addr);
        let tag = addr.get() & !(PAGE - 1);
        let slot = u32::try_from((tag / PAGE).strict_rem(u64::from(TLB_SLOTS))).unwrap();
        let (Some(table), Some((physical, writable))) = (&mut self.table, mapped) else { return Filled::Only(slot) };
        table.epoch = table.epoch.strict_add(1);
        let entry = &mut table.entries[usize::try_from(slot).unwrap()];
        let addend = physical.strict_mul(PAGE).wrapping_sub(tag);
        if write {
            if writable && !self.protected.contains(&physical) {
                *entry = [tag, tag, addend];
            }
        } else if entry[0] != tag {
            *entry = [tag, NEVER, addend];
        }
        Filled::Only(slot)
    }

    fn protect_code(&mut self, page: WidePage) -> bool {
        let Some((physical, _)) = self.mapped(page.start()) else { return false };
        self.protected.insert(physical);
        let map = self.map;
        if let Some(table) = &mut self.table {
            table.epoch = table.epoch.strict_add(1);
            for entry in &mut table.entries {
                if entry[1] != NEVER && page_of(Addr64::new(entry[1])).and_then(|page| map[page]).is_some_and(|(seen, _)| seen == physical) {
                    entry[1] = NEVER;
                }
            }
        }
        true
    }

    fn release_code(&mut self) {
        self.protected.clear();
    }
}
