//! mutex の放し方の性質。

use super::{Gave, Mutex, Refused};

/// 放せるのは持ち主だけで、一つ減り、最後の一つで持ち主が無くなる。
#[kani::proof]
#[kani::unwind(1)]
fn mutex_released() {
    let (owner, held, me): (Option<u32>, u32, u32) = (kani::any(), kani::any(), kani::any());
    let mut mutex = Mutex { signal: (), owner, recursion: held, abandoned: false, waiters: 0 };
    match mutex.release(me) {
        Err(Refused::NotOwner) => assert!(owner != Some(me) && mutex.owner == owner && mutex.recursion == held),
        Err(Refused::NoCount) => assert!(owner == Some(me) && held == 0),
        Ok(gave) => {
            assert!(owner == Some(me) && held - mutex.recursion == 1);
            assert!(mutex.owner == if held == 1 { None } else { owner });
            assert!((gave == Gave::Freed) == (held == 1));
        }
    }
}
