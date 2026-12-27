//! 別名を持つ、差分試験のメモリ。

use sake_cpu::exec::{Bus, MemFault};
use sake_guestmem::backing::Backing;
use sake_guestmem::backing::Generation;
use sake_guestmem::backing::Space;
use sake_guestmem::backing::Stamp;

/// 差分試験のメモリ ([`sake_harness::Ram`]) に、メモリの識別 ([`Backing::space`]) を足したもの。
/// 頁ごとの世代は、書き込みのたびに増える。見張りの世代 ([`Backing::watch_epoch`]) は、見張った頁 ([`Backing::watch`]) の
/// 世代が増えた書き込み (別名の頁から含む) と、見張りの集まりが変わるたびに進む。比べるのは内容と識別だけ (見張りは翻訳の側の都合)。
#[derive(Clone, Debug)]
pub(crate) struct Ram {
    pub(crate) mem: sake_harness::Ram,
    /// メモリの識別。
    pub(crate) space: u64,
    /// 真なら印を持たないメモリ ([`Backing::stamp`] が `None`。統括はいつも頁の世代を数え直す)。
    pub(crate) stampless: bool,
    pub(super) watched: sake_ordered::BTreeSet<u32>,
    pub(super) watch_epoch: u64,
}

impl PartialEq for Ram {
    fn eq(&self, other: &Ram) -> bool {
        self.mem == other.mem && self.space == other.space
    }
}

impl Eq for Ram {}

impl std::ops::Deref for Ram {
    type Target = sake_harness::Ram;

    fn deref(&self) -> &sake_harness::Ram {
        &self.mem
    }
}

impl std::ops::DerefMut for Ram {
    fn deref_mut(&mut self) -> &mut sake_harness::Ram {
        &mut self.mem
    }
}

/// CODE の頁の別名の頁。
pub(crate) const ALIAS: u32 = 0x6000;

impl Backing for Ram {
    fn generation(&self, page: sake_guestmem::Page) -> Generation {
        Generation { map: sake_guestmem::backing::MapId::Space(0), contents: self.mem.generation(page.number()) }
    }

    fn mapping(&self, _: sake_guestmem::Page) -> sake_guestmem::backing::MapId {
        sake_guestmem::backing::MapId::Space(0)
    }

    fn space(&self) -> Space {
        Space(self.space, 0)
    }

    /// 対応は変わらないので、印は書き込みの世代を進めた回数の和だけ (印を持たないメモリなら `None`)。
    fn stamp(&self) -> Option<Stamp> {
        (!self.stampless).then(|| Stamp { map: (self.space, 0), contents: self.mem.advanced() })
    }

    fn watch(&mut self, page: sake_guestmem::Page) {
        if self.watched.insert(page.number()) {
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
    }

    fn unwatch(&mut self) {
        if !self.watched.is_empty() {
            self.watched.clear();
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
    }

    fn watch_epoch(&self) -> u64 {
        self.watch_epoch
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        sake_guestmem::backing::Filled::Any
    }

    /// 表が無いので、どの頁も速い経路で書かれない。
    fn protect_code(&mut self, _: sake_guestmem::Page) -> bool {
        true
    }

    fn release_code(&mut self) {}
}

impl Ram {
    /// 全て 0 のメモリ。
    pub(crate) fn new(code_writable: bool) -> Ram {
        Ram { mem: sake_harness::Ram::new(code_writable), space: 0, stampless: false, watched: sake_ordered::BTreeSet::new(), watch_epoch: 0 }
    }

    /// `addr` の頁の世代。
    pub(crate) fn generation_of(&self, addr: u32) -> Generation {
        self.generation(sake_guestmem::Page::of(addr))
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.mem.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let before: Vec<u64> = self.watched.iter().map(|page| self.mem.generation(*page)).collect();
        let stored = self.mem.store(addr, data);
        let hit = self.watched.iter().zip(before).any(|(page, generation)| self.mem.generation(*page) != generation);
        if hit {
            self.watch_epoch = self.watch_epoch.wrapping_add(1);
        }
        stored
    }
}
