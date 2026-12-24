//! HeapAlloc・HeapReAlloc の容量の決め方 (`Capacity::of`) と受け付ける旗 (`accepted_flags`) の
//! 全ての入力についての性質。ブロックの置き場所、
//! 伸縮と中身の写し・0 埋め、ヒープの確かめと Windows 実機との照合は heapcreate・heap・sysmisc の縦断試験。

use super::{
    Capacity, HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, Requested, accepted_flags, align, largest,
};
use crate::win::word::Word;

/// 範囲: Capacity::of の全 u32 の要求と accepted_flags の全 u32 の旗、32 ビットと x64 の両方の幅。番地の幅の 2 倍の倍数への切り上げと 32 ビットを超える要求、受け付ける旗。
#[kani::proof]
#[kani::unwind(1)]
fn heap_block_rules() {
    let size: u32 = kani::any();
    let word: Word = kani::any();
    let unit = match word {
        Word::Narrow => 8,
        Word::Wide => 16,
    };
    assert_eq!(align(word), unit);
    match Capacity::of(Requested(size), word) {
        Some(capacity) => {
            let bytes = capacity.get();
            // 揃えの倍数で、要求 (0 は 1 として) 以上の最も小さいもの。
            assert_eq!(bytes % unit, 0);
            assert!(bytes >= size.max(1));
            assert!(bytes - size.max(1) < unit);
        }
        None => assert!(size > u32::MAX - (unit - 1)),
    }
    let flags: u32 = kani::any();
    assert_eq!(accepted_flags(flags), flags | HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY == HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY);
}

/// 答えは空いた範囲と残りのどれよりも短くなく、そのどれかに等しい。
#[kani::proof]
#[kani::unwind(6)]
fn heap_largest_free() {
    let (free, rest): ([u32; 4], u32) = (kani::any(), kani::any());
    let longest = largest(free.into_iter(), rest);
    assert!(longest >= rest && free.iter().all(|len| longest >= *len));
    assert!(longest == rest || free.contains(&longest));
}
