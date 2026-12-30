//! 試験の、オブジェクトの表とゲストのメモリ。


use sake_ordered::BTreeMap;
use sake_raster::geom::Size;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::calling::Calling;
use super::device::Device;
use super::object::{Buffer, Kind, Private};
use super::state::State;
use crate::common::table::{Object, Table};

pub(super) const DEVICE: u32 = 1;
pub(super) const AT: u32 = 0x1000;
/// 読み書きできない番地。
pub(super) const NOWHERE: u32 = 8;
const LENGTH: usize = 0x3000;

/// 装置を一つ持つ表と、`AT` からの 0 のメモリ。
pub(super) struct World {
    pub(super) objects: Table<Kind, Private>,
    pub(super) env: BTreeMap<u32, u8>,
}

impl World {
    /// 装置と、装置の持つ参照 1 の `others` の物。
    pub(super) fn with<const N: usize>(others: [(u32, Kind); N]) -> World {
        let state = State::new(false, Size { width: 4, height: 4 });
        let device = Device { factory: 9, creation: [0; 4], chain: 9, depth: None, target: 9, clip_status: [0; 2], palettes: BTreeMap::new(), gamma: Box::default(), implied: BTreeMap::new(), counting: BTreeMap::new(), state, lost: false, used_interval_one: false };
        let mut objects: Table<Kind, Private> = std::iter::once((DEVICE, Object::new(1, None, Kind::Device(Box::new(device))))).collect();
        objects.extend(others.into_iter().map(|(at, kind)| {
            let owner = kind.owner();
            (at, Object::new(1, owner, kind))
        }));
        World { objects, env: (AT..).take(LENGTH).map(|at| (at, 0)).collect() }
    }

    /// 装置と、番地 `at` のインデックスのバッファを持つ表。
    pub(super) fn indexed(at: u32) -> World {
        World::with([(at, Kind::IndexBuffer(buffer(0)))])
    }

    pub(super) fn lent(&mut self) -> Calling<'_> {
        Calling { objects: &mut self.objects, guest: Guest::sole(&mut self.env) }
    }

    pub(super) fn put(&mut self, at: u32, words: &[u32]) {
        crate::testing::put(&mut self.env, at, words);
    }

    pub(super) fn word(&mut self, at: u32) -> u32 {
        crate::testing::word(self.lent().guest, at)
    }

    /// `at` からの `N` 語。
    pub(super) fn words<const N: usize>(&mut self, at: u32) -> [u32; N] {
        super::calling::read_words(&mut self.lent().guest, Va::new(at)).expect("読める番地")
    }

    pub(super) fn refs(&self, at: u32) -> Option<u32> {
        self.objects.get(&at).map(|object| object.refs)
    }
}

/// 装置の、置き場所 `pool` の 16 バイトのバッファ。
pub(super) fn buffer(pool: u32) -> Buffer {
    Buffer { device: DEVICE, length: 16, usage: 0, form: 0, pool, base: Va::new(0x9000) }
}

pub(super) fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}
