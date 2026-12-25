//! スレッドの優先度の語 ([`Priority`]) と、ハンドルの指すもののスレッドの番号 (`thread_object`) の性質。Windows 実機との照合は guest/waitmany.c・
//! guest/suspended.c・guest/headless.c の縦断試験。
//! 子のプロセスのスレッドを断る腕は、規則 child-handles と `match` の網羅が守る (kome のプロセス ID は kome だけが作る)。

use super::{Kernel32Case, Object, Priority, ThreadRef, switched, thread_object};
use crate::host::Stream;

/// 全ての数で、答えは TRUE か FALSE で、実行待ちがあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn switch_answers() {
    let ready: usize = kani::any();
    let answer = switched(ready);
    assert!(answer <= 1 && (answer == 0) == (ready == 0));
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

/// スレッドだけがその番号と権利で、他の DLL のものは測っていないとして断り、残りはスレッドでない。
#[kani::proof]
#[kani::unwind(6)]
fn thread_objects() {
    let id: u32 = kani::any();
    let thread = ThreadRef { id, access: kani::any() };
    assert_eq!(thread_object(Some(Object::Thread(thread))), Ok(Some(thread)));
    for other in [Object::Desktop, Object::Station] {
        assert_eq!(thread_object(Some(other)), Err(Kernel32Case::RegistryKeyHandle));
    }
    for own in [None, Some(Object::Null), Some(Object::ConsoleOutput(Stream::Out)), Some(Object::Process(id))] {
        assert_eq!(thread_object(own), Ok(None));
    }
}
