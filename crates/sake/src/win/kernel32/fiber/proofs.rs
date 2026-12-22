//! ファイバーのフラグの読み方とスタックの大きさの決め方。切り替えの順・スレッド環境の欄・FLS・スタックの置き方と、Windows 実機との照合は guest/fiber.c の縦断試験。

use super::{keeps_floats, sizes};
use crate::pe::StackSizes;

#[kani::proof]
#[kani::unwind(1)]
fn fiber_flags() {
    let flags: u32 = kani::any();
    match keeps_floats(flags) {
        Some(true) => assert_eq!(flags, 1),
        Some(false) => assert_eq!(flags, 0),
        None => assert!(flags > 1),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn fiber_stack_sizes() {
    let image = StackSizes { reserve: kani::any(), commit: kani::any() };
    let (commit, reserve): (u32, u32) = (kani::any(), kani::any());
    let made = sizes(image, commit, reserve);
    assert_eq!(made.reserve, if reserve == 0 { image.reserve } else { reserve });
    assert_eq!(made.commit, if commit == 0 { image.commit } else { commit });
}
