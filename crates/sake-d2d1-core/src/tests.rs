//! 処理の試験が使うゲストの置き場。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::{Guest, Va};

pub(crate) fn process() -> ProcessId {
    ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

/// 番地 `at` から 32bit の語を順に置く。
pub(crate) fn put(memory: &mut BTreeMap<u32, u8>, at: u32, words: &[u32]) {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    Guest::new(memory, process()).write(Va::new(at), &bytes).unwrap();
}

/// 番地 `at` からの 32bit の語を `count` 個。
pub(crate) fn words(memory: &mut BTreeMap<u32, u8>, at: u32, count: u32) -> Vec<u32> {
    let mut guest = Guest::new(memory, process());
    (0..count).map(|index| u32::from_le_bytes(guest.read(Va::new(at.wrapping_add(index.wrapping_mul(4)))).unwrap())).collect()
}
