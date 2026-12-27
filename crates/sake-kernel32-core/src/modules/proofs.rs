//! モジュールの一覧の数の性質。

use super::{Room, listing};

/// 収まる数は、入れ物の 4 バイトずつの数も全ての数も超えず、どちらかに等しい。
#[kani::proof]
#[kani::unwind(1)]
fn module_listing() {
    let (size, many): (u32, u32) = (kani::any(), kani::any());
    let kept = listing(Room(size), many).kept;
    assert!(kept <= many && u64::from(kept) * 4 <= u64::from(size));
    assert!(kept == many || u64::from(size) < (u64::from(kept) + 1) * 4);
}
