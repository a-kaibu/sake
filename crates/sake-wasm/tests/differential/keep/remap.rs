//! 対応を変えるメモリと、その試験。

use sake_ordered::BTreeSet;
use sake_cpu::exec::{Bus, MemFault};
use sake_cpu::Reg;
use sake_guestmem::backing::{Backing, Fast, Generation, MapId, Space, Stamp};
use sake_guestmem::Page;
use crate::harness::{CODE, DATA, GATE, Ram};
use super::{C, Pair, ROUNDS, api_loop};

/// 頁ごとに対応を変えられるメモリ: [`Remap::remap`] で頁の中身を書かずに差し替え (別の実体を対応づけたのと同じ)、
/// その頁の対応の識別と、メモリ全体の対応の世代を変える。
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Remap {
    pub(super) ram: Ram,
    /// 対応の世代 (差し替えるたびに進む)。
    pub(super) maps: u64,
    /// 差し替えた頁と、そのときの対応の世代。
    pub(super) moved: BTreeSet<(u32, u64)>,
}

impl Remap {
    /// 頁 `addr` の中身を `bytes` (`addr` から) に差し替える。書き込みとしては数えない。
    pub(super) fn remap(&mut self, addr: u32, bytes: &[u8]) {
        self.maps = self.maps.checked_add(1).unwrap();
        let page = addr >> sake_guestmem::PAGE_BITS;
        self.moved.retain(|(known, _)| *known != page);
        self.moved.insert((page, self.maps));
        // 内容の並びは CODE から始まる。
        let at = usize::try_from(addr.checked_sub(CODE).unwrap()).unwrap();
        self.ram.mem.bytes[at..at.checked_add(bytes.len()).unwrap()].copy_from_slice(bytes);
    }
}

impl Bus for Remap {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.ram.store(addr, data)
    }
}

impl Backing for Remap {
    fn generation(&self, page: Page) -> Generation {
        Generation { map: self.mapping(page), contents: self.ram.generation(page).contents }
    }

    fn mapping(&self, page: Page) -> MapId {
        match self.moved.iter().find(|(known, _)| *known == page.number()) {
            Some((_, when)) => MapId::Page { backing: *when, offset: 0, prot: 7 },
            None => self.ram.mapping(page),
        }
    }

    fn space(&self) -> Space {
        self.ram.space()
    }

    fn stamp(&self) -> Option<Stamp> {
        self.ram.stamp().map(|stamp| Stamp { map: (stamp.map.0, self.maps), ..stamp })
    }

    fn watch(&mut self, page: Page) {
        self.ram.watch(page);
    }

    fn unwatch(&mut self) {
        self.ram.unwatch();
    }

    fn watch_epoch(&self) -> u64 {
        self.ram.watch_epoch()
    }

    fn fast(&self) -> Option<Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        sake_guestmem::backing::Filled::Any
    }

    fn protect_code(&mut self, page: Page) -> bool {
        self.ram.protect_code(page)
    }

    fn release_code(&mut self) {}
}

/// API の間に C の頁の対応が変わって中身が変われば (書き込みではないので見張りは進まない)、つないだ古い C へ
/// 移らない。つないだブロックの頁でない頁 (データの頁) の対応が変わっても、つなぎは残す。
#[test]
pub(super) fn a_remapped_linked_block_between_runs_runs_the_new_code() {
    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(Remap { ram, maps: 0, moved: BTreeSet::new() }, cpu);
    pair.api_rounds(Some(GATE), |pair, round| {
        if round == 2 {
            pair.both(|_, bus| bus.remap(DATA + 0x200, &[1, 2, 3]));
        }
    });
    assert_eq!(pair.got.0.reg(Reg::Edx), ROUNDS);
    assert!(pair.links.0 <= pair.blocks(), "データの頁の対応が変わっただけでつなぎ直した ({} 回)", pair.links.0);

    let (ram, cpu) = api_loop();
    let mut pair = Pair::new(Remap { ram, maps: 0, moved: BTreeSet::new() }, cpu);
    pair.api_rounds(Some(GATE), |pair, round| {
        if round == 5 {
            pair.both(|_, bus| bus.remap(C + 2, &[9]));
        }
    });
    assert_eq!(pair.got.0.reg(Reg::Edx), 4 + 9 * (ROUNDS - 4));
}
