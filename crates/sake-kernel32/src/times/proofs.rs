//! 使った時間の数え方の証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use super::{TICK, system, whole_ticks};

/// 全ての 64 ビットの時間で、数えた時間は使った時間を超えず、割り込みの間隔の一つ分より離れない。空きは核の時間を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn charged_time() {
    let ticks: u64 = kani::any();
    let counted = whole_ticks(ticks);
    assert!(counted <= ticks && ticks - counted < TICK);
    let user: u64 = kani::any();
    let [idle, kernel, spent] = system(kani::any(), user);
    assert!(idle == kernel && spent == user);
}
