//! スレッドの優先度の語の性質。Windows 実機との照合は guest/waitmany.c・guest/suspended.c の縦断試験。

use super::Priority;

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
