//! 権限の旗の性質。

use super::protection;
use kome::Access;

/// 任意の旗について、書けるのと実行できるのは旗の通りで、読めるのは三つの旗のどれかがあるときちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn linux_page_protection() {
    let bits: u32 = kani::any();
    let prot = protection(bits);
    assert_eq!(prot.allows(Access::Write), bits & 2 != 0);
    assert_eq!(prot.allows(Access::Execute), bits & 4 != 0);
    assert_eq!(prot.allows(Access::Read), bits & 7 != 0);
}
