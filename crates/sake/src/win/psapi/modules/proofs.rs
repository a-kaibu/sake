//! 入れ物に収まる数の証明。

use super::room;

/// 収まる数は、入れ物の 4 バイトずつの数も全ての数も超えず、どちらかに等しい。
#[kani::proof]
#[kani::unwind(1)]
fn psapi_module_room() {
    let (size, many): (u32, u32) = (kani::any(), kani::any());
    let kept = room(size, many);
    assert!(kept <= many && u64::from(kept) * 4 <= u64::from(size));
    assert!(kept == many || u64::from(size) < (u64::from(kept) + 1) * 4);
}
