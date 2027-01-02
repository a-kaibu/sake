use proptest::prelude::*;

use super::*;
use crate::thread::access::CURRENT_THREAD;
use crate::thread::calls::tests::{State, state};

/// 名前と指し先の番地。
const NAME: u32 = 0x4000;
const OUT: u32 = 0x40;

impl Describing for State {
    fn heap(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }
}

proptest! {
    /// 置いた説明は、0 で終わる新しいブロックに入って読み戻る。ブロックは短い説明でも 64 単位と幅ごとの先頭の分を持つ。
    #[test]
    fn a_description_is_read_back(units in prop::collection::vec(1_u16.., 0..200), wide in any::<bool>()) {
        let mut state = state();
        let text: Vec<u8> = units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect();
        state.heap.guest().write(Va::new(NAME), &text)?;
        prop_assert_eq!(set_thread_description(&mut state, (CURRENT_THREAD, Va::new(NAME)))?, Answer::new(FACILITY_NT));
        let (word, head) = if wide { (Word::Wide, 16) } else { (Word::Narrow, 8) };
        let out = WordOut::field(word, Va::new(OUT));
        prop_assert_eq!(get_thread_description(&mut state, (CURRENT_THREAD, out))?, Answer::new(FACILITY_NT));
        let block = u32::from_le_bytes(state.heap.guest().read(Va::new(OUT))?);
        let least = u32::try_from(units.len().max(64)).unwrap();
        prop_assert_eq!(state.heap.blocks.get(&block).copied(), Some(least.saturating_mul(2).saturating_add(2).saturating_add(head)));
        prop_assert_eq!(state.heap.read(Va::new(block), u32::try_from(text.len()).unwrap()), text);
        // スレッドでない物は型の違い、無いハンドルは無いハンドルで、指し先は NULL になる。
        let foreign = result(STATUS_OBJECT_TYPE_MISMATCH);
        prop_assert_eq!(get_thread_description(&mut state, (CURRENT_PROCESS, out))?, foreign);
        prop_assert_eq!(state.heap.read(Va::new(OUT), 4), vec![0; 4]);
        prop_assert_eq!(set_thread_description(&mut state, (Handle(0x40), Va::new(0)))?, result(STATUS_INVALID_HANDLE));
    }
}
