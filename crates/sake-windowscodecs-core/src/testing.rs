//! 試験で共通の、偽のゲストのメモリの読み方。

use sake_ordered::BTreeMap;

/// `at` からの `len` バイト。
pub(crate) fn bytes(memory: &BTreeMap<u32, u8>, at: u32, len: u32) -> Vec<u8> {
    (0..len).map(|i| *memory.get(&at.wrapping_add(i)).unwrap()).collect()
}

/// `at` の 32 ビット。
pub(crate) fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(bytes(memory, at, 4).try_into().unwrap())
}
