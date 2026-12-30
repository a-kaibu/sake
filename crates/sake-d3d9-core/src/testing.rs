//! 試験のゲストのメモリ。

use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

/// `at` から `words` を小さい方からのバイトの並びで置く。
pub(crate) fn put(env: &mut BTreeMap<u32, u8>, at: u32, words: &[u32]) {
    for (at, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
        env.insert(at, byte);
    }
}

/// `at` の語。
pub(crate) fn word(mut guest: Guest<'_>, at: u32) -> u32 {
    u32::from_le_bytes(guest.read(Va::new(at)).expect("読める番地"))
}
