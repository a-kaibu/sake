//! ヒープの旗と境の、全ての値についての性質。

use super::{HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, Heaps, PROCESS_HEAP, Target, Which, align};
use sake_winapi::word::Word;

/// ブロックの境は幅ごとに 8 と 16 で、プロセスのヒープは二つの旗だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn heap_block_rules() {
    let word: Word = kani::any();
    let unit = match word {
        Word::Narrow => 8,
        Word::Wide => 16,
    };
    assert_eq!(align(word).bytes(), unit);
    let flags: u32 = kani::any();
    let taken = flags | HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY == HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY;
    assert_eq!(matches!(Heaps::default().which(Target { heap: PROCESS_HEAP, flags }), Ok(Which::Process)), taken);
}
