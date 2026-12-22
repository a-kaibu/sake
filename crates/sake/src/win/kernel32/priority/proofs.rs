//! スレッドの関数に渡されたハンドルの指す先 (`thread_of`) と、優先度の語 ([`Priority`]) の性質。Windows 実機との照合は
//! guest/suspended.c・semaphore.c・waitmany.c の縦断試験。
//! 子のプロセスのスレッドを断る腕は、規則 child-handles と `match` の網羅が守る (kome のプロセス ID は kome だけが作る)。

use super::{Priority, thread_of};
use crate::win::handles::Object;

/// スレッドのハンドルだけがその番号を答え、コンソール・自分のプロセス・トークンは番号を持たない。任意の番号と権利。
#[kani::proof]
#[kani::unwind(4)]
fn priority_thread_of() {
    let word: u32 = kani::any();
    assert!(matches!(thread_of(&Object::Thread(word)), Ok(Some(id)) if id == word));
    for object in [Object::ConsoleInput, Object::Process(word), Object::Token(word)] {
        assert!(matches!(thread_of(&object), Ok(None)));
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
