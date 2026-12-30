//! 処理の試験が使うゲストの置き場。

use crate::made::{Factories, Shaper};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;

/// 番地 `at` から 32bit の語を順に置く。
pub(crate) fn put(memory: &mut BTreeMap<u32, u8>, at: u32, words: &[u32]) {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Guest::sole(memory).write(Va::new(at), &bytes).unwrap();
}

/// 番地 `at` からの 32bit の語を `count` 個。
pub(crate) fn words(memory: &mut BTreeMap<u32, u8>, at: u32, count: u32) -> Vec<u32> {
    let mut guest = Guest::sole(memory);
    (0..count).map(|index| u32::from_le_bytes(guest.read(Va::new(at.wrapping_add(index.wrapping_mul(4)))).unwrap())).collect()
}

/// 戻り値 `value` と、読み戻した中身 `blocks` (語の並び) の答え。
pub(crate) fn returned(value: u32, blocks: &[&[u32]]) -> Returned {
    let blocks = blocks.iter().map(|words| words.iter().flat_map(|word| word.to_le_bytes()).collect()).collect();
    Returned { value, blocks }
}

/// 番地 `from` から `to` の前までを 0 にして、0x200 の物の表 (0x300) の `slot` 番目を 0x1000 + `slot` にする。
pub(crate) fn object_table(memory: &mut BTreeMap<u32, u8>, to: u32, slots: u32) {
    memory.extend((0x200..to).map(|at| (at, 0)));
    put(memory, 0x200, &[0x300]);
    put(memory, 0x300, &(0..slots).map(|slot| 0x1000_u32.wrapping_add(slot)).collect::<Vec<_>>());
}

/// 1 番地だけが工場の模型。
pub struct OneFactory;

impl Factories for OneFactory {
    fn is_factory(&self, at: u32) -> bool {
        at == 1
    }

    fn geometry_factory(&self, _at: u32) -> Option<u32> {
        None
    }
}

/// 工場が 1 番地だけの、作る方法の見る物。
pub fn shaper(memory: &mut BTreeMap<u32, u8>) -> Shaper<'_> {
    Shaper { factories: &OneFactory, guest: Guest::sole(memory) }
}
