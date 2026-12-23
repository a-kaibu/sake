//! HeapAlloc・HeapReAlloc の容量の決め方 (`Capacity::of`) と受け付ける旗 (`accepted_flags`)、HeapSetInformation
//! の決め方 (`information_step`・`compatibility_answer`) の全ての入力についての性質。ブロックの置き場所、
//! 伸縮と中身の写し・0 埋め、ヒープの確かめと Windows 実機との照合は heapcreate・heap・sysmisc の縦断試験。

use super::{
    AfterHeap, Capacity, HEAP_NO_SERIALIZE, HEAP_ZERO_MEMORY, HeapClass, Requested, Step, accepted_flags, align,
    compatibility_answer, information_step, largest,
};
use crate::win::api::TRUE;
use crate::win::ctx::FromArg;
use crate::win::error::WinError;
use crate::win::word::Word;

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

#[kani::proof]
#[kani::unwind(1)]
fn heap_set_information_steps() {
    let (raw, info, length, value): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    let step = information_step(HeapClass::from_arg(raw), info, length);
    match raw {
        1 => assert_eq!(step, Step::Done(TRUE)),
        3 if info == 0 => assert_eq!(step, Step::Fail(WinError::INVALID_PARAMETER)),
        3 => assert_eq!(step, Step::Unmeasured),
        0 if length < 4 => assert_eq!(step, Step::Heap(AfterHeap::TooShort)),
        0 => assert_eq!(step, Step::Heap(AfterHeap::ReadValue)),
        _ => assert_eq!(step, Step::Heap(AfterHeap::Done)),
    }
    assert_eq!(compatibility_answer(value), if value == 2 { None } else { Some(WinError::GEN_FAILURE) });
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
