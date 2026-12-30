//! 試験の偽のゲストのメモリ。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_winapi::guest::Va;

/// `at` から `into` の長さだけ読む (書いていない番地は 0)。
pub(crate) fn load(memory: &BTreeMap<u32, u8>, at: Va, into: &mut [u8]) {
    for (byte, address) in into.iter_mut().zip(at.get()..) {
        *byte = memory.get(&address).copied().absent(Absent::NotFound, 0);
    }
}

/// `at` へ `bytes` を書く。
pub(crate) fn store(memory: &mut BTreeMap<u32, u8>, at: Va, bytes: &[u8]) {
    for (&byte, address) in bytes.iter().zip(at.get()..) {
        memory.insert(address, byte);
    }
}
