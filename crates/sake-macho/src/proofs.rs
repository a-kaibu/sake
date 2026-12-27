//! Kani の証明。

use crate::{PAGE, Rights, page_after, page_of};

/// 頁の境は番地に最も近いもの。終わりの境は、最後の頁の途中からだけ 0 へ回る。
#[kani::proof]
#[kani::unwind(1)]
fn page_boundaries_are_the_nearest() {
    let at: u64 = kani::any();
    let (before, after) = (page_of(at), page_after(at));
    assert!(before % PAGE == 0 && before <= at && at - before < PAGE);
    assert!(after % PAGE == 0);
    if at <= u64::MAX - (PAGE - 1) {
        assert!(after >= at && after - at < PAGE);
    } else {
        assert!(after == 0);
    }
}

/// 権限は、頼む値と上限の両方にあり、読みもあるときだけ働く。
#[kani::proof]
#[kani::unwind(1)]
fn a_right_needs_both_masks_and_reading() {
    let (now, most): (u32, u32) = (kani::any(), kani::any());
    let (rights, both) = (Rights::of(crate::Masks { now, most }), now & most);
    let reads = both & 1 != 0;
    assert!(rights.reads() == reads);
    assert!(rights.writes() == (reads && both & 2 != 0));
    assert!(rights.executes() == (reads && both & 4 != 0));
}
