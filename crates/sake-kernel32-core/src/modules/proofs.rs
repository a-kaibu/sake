//! モジュールの一覧の数の性質。

use sake_winapi::word::Word;

use super::{Room, listing};

/// 収まる数は、入れ物の番地の幅ずつの数も全ての数も超えず、どちらかに等しい。
#[kani::proof]
#[kani::unwind(1)]
fn module_listing() {
    let (size, many, wide): (u32, u32, bool) = (kani::any(), kani::any(), kani::any());
    let (width, each) = if wide { (Word::Wide, 8) } else { (Word::Narrow, 4) };
    let kept = listing(Room(size), many, width).kept;
    assert!(kept <= many && u64::from(kept) * each <= u64::from(size));
    assert!(kept == many || u64::from(size) < (u64::from(kept) + 1) * each);
}
