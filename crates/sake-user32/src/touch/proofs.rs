//! RegisterTouchWindow の旗の受け方の性質。Windows 実機との照合は guest/rawinput.c の縦断試験。

use super::accepted;
use crate::input::cases::InputCase;

/// 全ての旗で: 下の 2 ビットの外があれば受けず、受けるのは 0 と 2 だけ、断るのは TWF_FINETOUCH のある残りだけ。
#[kani::proof]
#[kani::unwind(1)]
fn touch_flags() {
    let flags: u32 = kani::any();
    match accepted(flags) {
        Ok(true) => assert!(flags == 0 || flags == 2),
        Ok(false) => assert!(flags > 3),
        Err(case) => assert!(case == InputCase::FineTouch && (flags == 1 || flags == 3)),
    }
}
