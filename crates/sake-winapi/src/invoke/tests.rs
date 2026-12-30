use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Argument, Invoke, Slot};
use crate::args::ComObject;
use crate::guest::{Guest, Va};
use crate::step::Halt;

proptest! {
    /// 呼び先は今の表のその位置の語で、最初の引数はオブジェクト自身。表が読めなければ障害。
    #[test]
    fn a_method_is_found_in_the_current_table(entries in prop::collection::vec(any::<u32>(), 1..8), slot in 0_u32..12, rest in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = BTreeMap::default();
        for (at, byte) in (0x40..).zip(entries.iter().flat_map(|entry| entry.to_le_bytes())) {
            memory.insert(at, byte);
        }
        for (at, byte) in (0x10..).zip(0x40_u32.to_le_bytes()) {
            memory.insert(at, byte);
        }
        let mut guest = Guest::sole(&mut memory);
        prop_assert!(guest.read::<4>(Va::new(0x10)).is_ok());
        let made = Invoke::method(&mut guest, ComObject(0x10), Slot(slot), vec![Argument::Value(rest)]);
        match entries.get(usize::try_from(slot).unwrap()) {
            Some(&target) => prop_assert_eq!(made, Ok(Invoke { target, args: vec![Argument::Value(0x10), Argument::Value(rest)] })),
            None => prop_assert!(matches!(made, Err(Halt::Fault(_)))),
        }
    }
}
