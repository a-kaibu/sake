//! 処理の関数の分け合う操作の性質。

use proptest::prelude::*;
use sake_winapi::guest::Va;
use sake_winapi::word::Word;

use super::heap_copy;
use crate::shell::testing::Alone;

proptest! {
    #[test]
    fn a_copy_stands_in_its_own_block(texts in prop::collection::vec(prop::collection::vec(any::<u8>(), 1..64), 1..8)) {
        let mut state = Alone::new(Word::Narrow);
        let blocks: Vec<u32> = texts.iter().map(|bytes| heap_copy(&mut state, bytes).unwrap()).collect();
        prop_assert_eq!(state.held(), texts.len());
        for (block, bytes) in blocks.iter().zip(&texts) {
            prop_assert_eq!(&state.tree.process.memory.guest().read_vec(Va::new(*block), bytes.len()).unwrap(), bytes);
        }
    }
}
