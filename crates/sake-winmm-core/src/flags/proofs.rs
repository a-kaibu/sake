//! 旗の欄の性質。

use super::{CALLBACK_TYPE, WAIT, callback_type, without_wait};

/// 欄は決まったビットだけを残すか下ろす。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_flag_fields() {
    let flags: u32 = kani::any();
    assert!(callback_type(flags) & !CALLBACK_TYPE == 0 && callback_type(flags) | flags == flags);
    assert!(without_wait(flags) & WAIT == 0 && without_wait(flags) | (flags & WAIT) == flags);
}
