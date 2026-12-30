use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Argument, Invoke, Slot};
use crate::args::ComObject;
use crate::guest::{Guest, Va};
use crate::step::Halt;
use crate::word::Word;

/// 幅 `word` の番地のバイト。
fn placed(value: u32, word: Word) -> Vec<u8> {
    let wide = u64::from(value).to_le_bytes();
    wide.into_iter().take(usize::try_from(word.size()).unwrap()).collect()
}

proptest! {
    /// 呼び先は今の表のその位置の語で、最初の引数はオブジェクト自身。表が読めなければ障害。
    #[test]
    fn a_method_is_found_in_the_current_table(entries in prop::collection::vec(any::<u32>(), 1..8), slot in 0_u32..12, rest in any::<u32>(), wide in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let mut memory: BTreeMap<u32, u8> = BTreeMap::default();
        for (at, byte) in (0x40..).zip(entries.iter().flat_map(|entry| placed(*entry, word))) {
            memory.insert(at, byte);
        }
        for (at, byte) in (0x10..).zip(placed(0x40, word)) {
            memory.insert(at, byte);
        }
        let mut guest = Guest::sole(&mut memory);
        prop_assert!(guest.read::<4>(Va::new(0x10)).is_ok());
        let made = Invoke::method(&mut guest, (ComObject(0x10), word), Slot(slot), vec![Argument::Value(rest)]);
        match entries.get(usize::try_from(slot).unwrap()) {
            Some(&target) => prop_assert_eq!(made, Ok(Invoke { target, args: vec![Argument::Value(0x10), Argument::Value(rest)] })),
            None => prop_assert!(matches!(made, Err(Halt::Fault(_)))),
        }
    }
}
