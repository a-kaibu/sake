//! 警告可能な待ちの割り込みの受け方 (`alerts`) の性質。Windows 実機との照合は guest/waittimer.c の縦断試験。

use kome::Interruptible;

use super::alerts;

/// APC を積む API が無いので、警告可能かによらず待ちは割り込みを受けない。
#[kani::proof]
#[kani::unwind(1)]
fn wait_alertable_without_apcs() {
    let alertable: u32 = kani::any();
    assert!(matches!(alerts(alertable), Interruptible::No));
}
