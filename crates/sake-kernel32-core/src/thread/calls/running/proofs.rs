//! 停止の数の上限と、譲った答えの性質。Windows 実機との照合は guest/suspend.c・guest/waitmany.c・guest/suspended.c・
//! guest/headless.c の縦断試験。

use super::{below_limit, switched};

/// 止められるのは数が 127 に足りないときだけで、止めた後の数は 127 を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn suspend_limit() {
    let previous: u32 = kani::any();
    assert_eq!(below_limit(previous), previous <= 126);
}

/// 全ての数で、答えは TRUE か FALSE で、実行待ちがあるときだけ TRUE。
#[kani::proof]
#[kani::unwind(1)]
fn switch_answers() {
    let ready: usize = kani::any();
    let answer = switched(ready);
    assert!(answer <= 1 && (answer == 0) == (ready == 0));
}
