//! IMalloc::DidAlloc の答え (`did_of`・`did_word`) の性質。割り当てと Windows 実機との照合は guest/shmalloc.c。

use super::{Did, did_of, did_word};

/// NULL はブロックかどうかに関わらず -1、他はブロックなら 1、でなければ 0。
#[kani::proof]
fn ole32_malloc_answers() {
    let block: u32 = kani::any();
    let ours: bool = kani::any();
    let did = did_of(block, ours);
    let word = did_word(did);
    if block == 0 {
        assert_eq!((did, word), (Did::Null, u32::MAX));
    } else if ours {
        assert_eq!((did, word), (Did::Ours, 1));
    } else {
        assert_eq!((did, word), (Did::Other, 0));
    }
}
