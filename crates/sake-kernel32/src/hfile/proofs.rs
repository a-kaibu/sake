//! 閉じた答えの証明 (`closed`)。

use super::closed;

/// 閉じたときだけ 0。
#[kani::proof]
#[kani::unwind(1)]
fn hfile_closed() {
    let answer: u32 = kani::any();
    assert_eq!(closed(answer) == 0, answer != 0);
    assert_eq!(closed(answer) == u32::MAX, answer == 0);
}
