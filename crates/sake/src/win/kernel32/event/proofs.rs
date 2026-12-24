//! SetEvent と ResetEvent が kome の合図に置く数。ハンドルの種類の見分けと待ちとの関係、最後のエラーと
//! Windows 実機との照合は guest/resetevent.c の縦断試験。

use super::Mark;

/// 範囲: 2 つの変え方。
#[kani::proof]
#[kani::unwind(1)]
fn event_mark_counts() {
    let set: bool = kani::any();
    let how = if set { Mark::Set } else { Mark::Reset };
    assert_eq!(how.count(), u64::from(set));
}
