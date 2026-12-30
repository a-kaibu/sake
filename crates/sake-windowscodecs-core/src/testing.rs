//! 試験で共通の、偽のゲストのメモリの読み方。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use crate::guestly::Lent;
use crate::listed::Listed;
use crate::source::Objects;

/// ゲストの源。物の番地に表があり、表の番号ごとの呼び先は [`TARGETS`] から。
pub(crate) const SOURCE: u32 = 0x1000;
const TABLE: u32 = 0x2000;
pub(crate) const TARGETS: u32 = 0x9000;

/// [`SOURCE`] の物と表のあるメモリ。
pub(crate) fn source_memory() -> BTreeMap<u32, u8> {
    let object = (SOURCE..).zip(TABLE.to_le_bytes());
    let table = (0_u32..8).flat_map(|slot| (TABLE.saturating_add(slot.saturating_mul(4))..).zip(TARGETS.saturating_add(slot).to_le_bytes()));
    object.chain(table).collect()
}

/// 試験のプロセスから見た `memory`。
pub(crate) fn guest(memory: &mut BTreeMap<u32, u8>) -> Guest<'_> {
    Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)))
}

/// 初期化の方法に貸す状態。
pub(crate) fn lent<'a>(objects: &'a mut Objects, listed: &'a mut Listed, memory: &'a mut BTreeMap<u32, u8>) -> Lent<'a> {
    Lent { objects, listed, guest: guest(memory) }
}

/// `at` からの `len` バイト。
pub(crate) fn bytes(memory: &BTreeMap<u32, u8>, at: u32, len: u32) -> Vec<u8> {
    (0..len).map(|i| *memory.get(&at.wrapping_add(i)).unwrap()).collect()
}

/// `at` の 32 ビット。
pub(crate) fn word(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(bytes(memory, at, 4).try_into().unwrap())
}

/// 源の種類のどれか。
pub(crate) fn kinds() -> impl proptest::strategy::Strategy<Value = crate::holds::Kind> {
    use proptest::prelude::*;

    use crate::holds::Kind;
    prop_oneof![Just(Kind::Bitmap), Just(Kind::Clipper), Just(Kind::Filter)]
}
