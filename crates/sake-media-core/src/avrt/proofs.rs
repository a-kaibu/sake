//! 仕事のハンドルの性質。Windows 実機との照合は guest/avrtset.c の縦断試験。

use super::{HANDLE_STEP, next_handle};

/// 次のハンドルは前のハンドルより大きく (0 にならない)、使い切ったときだけ無い。
#[kani::proof]
#[kani::unwind(1)]
fn avrt_handles() {
    let last: u32 = kani::any();
    match next_handle(last) {
        Some(handle) => assert!(handle > last),
        None => assert!(last > u32::MAX - HANDLE_STEP),
    }
}
