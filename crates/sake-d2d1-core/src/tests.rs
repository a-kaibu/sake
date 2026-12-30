//! 処理の試験が使うゲストの置き場。

use crate::made::{Factories, Shaper};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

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
