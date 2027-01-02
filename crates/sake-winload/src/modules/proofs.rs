//! 読み込んだ数の数え方の性質。

use super::{Counting, counted};

/// 外れない DLL は何も変わらず、数えるなら一つ増え、あふれるときだけ断る。留めれば数はそのままで外れない。
#[kani::proof]
#[kani::unwind(1)]
fn plug_counts() {
    let (loads, pinned): (u32, bool) = (kani::any(), kani::any());
    assert_eq!(counted(loads, pinned, Counting::Unchanged), Some((loads, pinned)));
    assert_eq!(counted(loads, pinned, Counting::Pinned), Some((loads, true)));
    match counted(loads, pinned, Counting::Added) {
        Some((after, still)) => assert!(still == pinned && u64::from(after) == u64::from(loads) + u64::from(!pinned)),
        None => assert!(loads == u32::MAX && !pinned),
    }
}
