//! キーボードの試験の支え。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::calls::Keyboard;

pub(super) const KEYS: u32 = 0x0001_0000;
pub(super) const OUT: u32 = 0x0002_0000;

/// `KEYS` に 256 バイト、`OUT` に書ける 1024 バイト。
pub(super) fn memory(keys: &[u8; 256]) -> BTreeMap<u32, u8> {
    let mut memory = BTreeMap::new();
    for (&byte, at) in keys.iter().zip(KEYS..) {
        memory.insert(at, byte);
    }
    for at in (OUT..).take(1024) {
        memory.insert(at, 0xEE);
    }
    memory
}

pub(super) fn keyboard(memory: &mut BTreeMap<u32, u8>) -> Keyboard<'_> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    Keyboard { guest: Guest::new(memory, process), own: Some(7), keys: None, wide_program: false }
}

pub(super) fn taken(memory: &BTreeMap<u32, u8>, len: usize) -> Vec<u8> {
    (OUT..).take(len).map(|at| memory.get(&at).copied().absent(Absent::Unset, 0)).collect()
}
