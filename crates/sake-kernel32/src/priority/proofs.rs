//! 譲った答え (`switched`) の性質。Windows 実機との照合は guest/waitmany.c・
//! guest/suspended.c・guest/headless.c の縦断試験。

use crate::priority::switched;

/// 全ての数で、答えは TRUE か FALSE で、実行待ちがあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn switch_answers() {
    let ready: usize = kani::any();
    let answer = switched(ready);
    assert!(answer <= 1 && (answer == 0) == (ready == 0));
}
