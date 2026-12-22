//! スレッドの優先度の語 ([`Priority`]) の性質。Windows 実機との照合は guest/waitmany.c の縦断試験。

use super::{Priority, switched};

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
