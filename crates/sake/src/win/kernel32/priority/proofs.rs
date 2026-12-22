//! スレッドの優先度の語 ([`Priority`]) と、ハンドルの指すもののスレッドの番号 (`thread_id`) の性質。Windows 実機との照合は guest/waitmany.c・
//! guest/suspended.c・guest/headless.c の縦断試験。

use super::{Kernel32Case, Object, Priority, thread_id};
use crate::host::Stream;

/// スレッドだけがその番号で、他の DLL のものは測っていないとして断り、残りはスレッドでない。
#[kani::proof]
#[kani::unwind(6)]
fn thread_objects() {
    let id: u32 = kani::any();
    assert_eq!(thread_id(Some(Object::Thread(id))), Ok(Some(id)));
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(thread_id(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::ConsoleInput), Some(Object::ConsoleOutput(Stream::Out)), Some(Object::Process(id))] {
        assert_eq!(thread_id(own), Ok(None));
    }
}

/// 32 ビットの全ての語で、THREAD_PRIORITY_* の 7 つだけが優先度になり、その語へ戻る。
#[kani::proof]
#[kani::unwind(1)]
fn thread_priorities_round_trip() {
    let word: u32 = kani::any();
    let known = matches!(word.cast_signed(), -15 | -2..=2 | 15);
    match Priority::of(word) {
        Some(priority) => assert!(known && priority.word() == word),
        None => assert!(!known),
    }
}
