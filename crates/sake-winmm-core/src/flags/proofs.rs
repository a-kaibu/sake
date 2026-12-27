//! 旗の欄の性質。

use super::{CALLBACK_TYPE, CallbackKind, UNACCEPTED, WAIT, callback_kind, unaccepted, without_wait};

/// 欄は決まったビットだけを残すか下ろす。
#[kani::proof]
#[kani::unwind(1)]
fn winmm_flag_fields() {
    let flags: u32 = kani::any();
    assert!(callback_kind(flags) == callback_kind(flags & CALLBACK_TYPE));
    assert!((callback_kind(flags) == CallbackKind::Thread) == (flags & CALLBACK_TYPE == 0x0002_0000));
    assert!(unaccepted(flags) == (flags & UNACCEPTED != 0));
    assert!(without_wait(flags) & WAIT == 0 && without_wait(flags) | (flags & WAIT) == flags);
}
