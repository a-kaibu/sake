//! 権限の性質。

use super::{Allowed, granting};
use kome::Access;

/// 許すアクセスの任意の組について、書けるのと実行できるのは求めた通りで、読めるのはどれかを許すときちょうど。
#[kani::proof]
#[kani::unwind(1)]
fn process_page_protection() {
    let (read, write, execute): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let prot = granting(Allowed { read, write, execute });
    assert_eq!(prot.allows(Access::Write), write);
    assert_eq!(prot.allows(Access::Execute), execute);
    assert_eq!(prot.allows(Access::Read), read || write || execute);
}
