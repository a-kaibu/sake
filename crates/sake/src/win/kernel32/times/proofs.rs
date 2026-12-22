//! 使った時間の数え方の証明。Windows 実機との照合は guest/procthr.c の縦断試験。

use super::{TICK, charged, system};

/// 全ての 64 ビットの時間で、数えた時間は割り込みの間隔の倍数で、使った時間を超えず、一つ分より離れない。空きは核の時間を超えない。
#[kani::proof]
#[kani::unwind(1)]
fn charged_time() {
    let nanos: u64 = kani::any();
    let counted = charged(nanos);
    assert!(counted <= nanos / 100 && nanos / 100 - counted < TICK);
    let [idle, kernel, user] = system(kani::any(), nanos);
    assert!(idle <= kernel && user == counted);
}
