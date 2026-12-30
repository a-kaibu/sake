//! IMalloc のメソッド。CoTaskMem の関数と同じヒープを使う。

use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Flow, Waiting, did_of, did_word, give_back, heap_operation, heaped, resize, take};
use crate::cases::Ole32Case;

/// AddRef と Release の答え (guest/shmalloc.golden の ref.*)。
const MALLOC_REFS: u32 = 1;
/// GetSize の NULL の答え (guest/shmalloc.golden の size.null)。
const NULL_SIZE: u32 = u32::MAX;

/// `this` が覚えた IMalloc `malloc` か (CoGetMalloc・SHGetMalloc が書いた番地だけを IMalloc の全ての関数が受ける)。
///
/// # 契約
/// - 後: IMalloc を作っていて、その番地が `this` なら真 @kani(ole32_malloc_gate)
pub(super) const fn is_malloc(malloc: Option<u32>, this: u32) -> bool {
    matches!(malloc, Some(malloc) if malloc == this)
}

/// IMalloc の関数の受ける番地か。CoGetMalloc・SHGetMalloc が書いた番地だけを受ける。
fn check_malloc(malloc: Option<u32>, this: ComObject) -> Result<(), Halt> {
    if is_malloc(malloc, this.0) { Ok(()) } else { Err(Halt::Refused(Ole32Case::NotMalloc.into())) }
}

heap_operation!(
    /// `IMalloc::Alloc`。
    Alloc, (ComObject, DataLength), Option<u32>, |malloc, (this, size): (ComObject, DataLength)| {
        check_malloc(malloc, this)?;
        Ok(take(size.0))
    }
);

heap_operation!(
    /// `IMalloc::Realloc`。
    Realloc, (ComObject, Va, DataLength), Option<u32>, |malloc, (this, block, size): (ComObject, Va, DataLength)| {
        check_malloc(malloc, this)?;
        Ok(resize(block.get(), size.0))
    }
);

heap_operation!(
    /// `IMalloc::Free`。
    Free, (ComObject, Va), Option<u32>, |malloc, (this, block): (ComObject, Va)| {
        check_malloc(malloc, this)?;
        Ok(give_back(block.get()))
    }
);

heap_operation!(
    /// `IMalloc::GetSize`。NULL は 0xFFFFFFFF。
    GetSize, (ComObject, Va), Option<u32>, |malloc, (this, block): (ComObject, Va)| {
        check_malloc(malloc, this)?;
        Ok(if block.get() == 0 { Step::Done(Answer::new(NULL_SIZE)) } else { Step::Ask(Heap::Size(block.get()), Waiting::Size) })
    }
);

heap_operation!(
    /// `IMalloc::DidAlloc`。
    DidAlloc, (ComObject, Va), Option<u32>, |malloc, (this, block): (ComObject, Va)| {
        check_malloc(malloc, this)?;
        let block = block.get();
        Ok(if block == 0 { Step::Done(Answer::new(did_word(did_of(0, false)))) } else { Step::Ask(Heap::Size(block), Waiting::Ours(block)) })
    }
);

/// `IMalloc::AddRef` と `IMalloc::Release`。
///
/// # Errors
///
/// IMalloc でない番地は扱わない。
pub fn malloc_ref(malloc: Option<u32>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    check_malloc(malloc, this)?;
    Ok(Answer::new(MALLOC_REFS))
}

/// `IMalloc::HeapMinimize` (戻り値の無い関数)。何もしない。
///
/// # Errors
///
/// IMalloc でない番地は扱わない。
pub fn heap_minimize(malloc: Option<u32>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    check_malloc(malloc, this)?;
    Ok(Answer::new(0))
}
