//! IMalloc::DidAlloc の答え (`did_of`・`did_word`) と、IMalloc の関数が受ける番地 (`is_malloc`)・CoGetMalloc の文脈 (`task_context`)・解放を受ける番地 (`freed_or_null`)・伸縮の扱い (`resizing`) の性質。割り当てと Windows 実機との照合は guest/shmalloc.c。

use super::imalloc::is_malloc;
use super::{Did, Resizing, did_of, did_word, freed_or_null, resizing, task_context};

/// NULL はブロックかどうかに関わらず -1、他はブロックなら 1、でなければ 0。
#[kani::proof]
#[kani::unwind(1)]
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

/// IMalloc の関数は覚えた IMalloc の番地だけを受け、作る前はどの番地も受けない。CoGetMalloc は MEMCTX_TASK (1) だけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_malloc_gate() {
    let this: u32 = kani::any();
    let made: u32 = kani::any();
    assert!(!is_malloc(None, this));
    assert_eq!(is_malloc(Some(made), this), made == this);
    let context: u32 = kani::any();
    assert_eq!(task_context(context), context == 1);
}

/// IMalloc::Free と CoTaskMemFree は、NULL と解放できたブロックだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_task_free() {
    let (block, freed): (u32, bool) = kani::any();
    assert_eq!(freed_or_null(block, freed).is_err(), block != 0 && !freed);
}

/// Realloc は NULL なら大きさによらず新しいブロック、他は大きさ 0 だけが解放。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_resizing() {
    let (block, size): (u32, u32) = kani::any();
    let expected = if block == 0 {
        Resizing::Fresh
    } else if size == 0 {
        Resizing::Free
    } else {
        Resizing::Resize
    };
    assert_eq!(resizing(block, size), expected);
}
