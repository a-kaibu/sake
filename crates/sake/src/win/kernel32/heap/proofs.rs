//! HeapAlloc の揃えと、受け付ける旗 (`accepted_flags`) の全ての入力についての性質。容量の決め方は `sake-kernel32-core`。ブロックの
//! 置き場所、伸縮と中身の写し・0 埋め、ヒープの確かめと Windows 実機との照合は heapcreate・heap・sysmisc の縦断試験。

use super::{HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, accepted_flags, align};
use crate::win::word::Word;

/// 揃えは番地の幅の 2 倍で、受け付ける旗は HEAP_NO_SERIALIZE と HEAP_ZERO_MEMORY の組だけ。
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
    assert_eq!(accepted_flags(flags), flags | HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY == HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY);
}
