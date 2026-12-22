//! 使い回す行の性質。Windows の実機との照合は guest/wicorder.golden の試験。

use super::{Origin, kept};

/// 任意の場所。番目は元の印にする。
fn any_slot(at: usize) -> Option<(u32, Origin)> {
    if kani::any() { Some((kani::any(), if kani::any() { Origin::Held(at) } else { Origin::Read(at) })) } else { None }
}

/// 四つの場所の全ての置き方で: 使い回すのは範囲の中にある同じ番目の行だけで、範囲にその行があれば必ず使い回す。
#[kani::proof]
#[kani::unwind(6)]
fn kept_rows_are_the_same_row() {
    let slots = [any_slot(0), any_slot(1), any_slot(2), any_slot(3)];
    let (at, reach, row): (usize, usize, u32) = kani::any();
    let place: usize = kani::any();
    kani::assume(place < slots.len());
    let inside = place >= at && place - at < reach;
    match kept(&slots, at, reach, row) {
        Some(Origin::Held(from) | Origin::Read(from)) => {
            assert!(from >= at && from - at < reach);
            assert!(slots[from].is_some_and(|(held, _)| held == row));
            // 前の場所に同じ行は無い。
            assert!(!(inside && place < from && slots[place].is_some_and(|(held, _)| held == row)));
        }
        None => assert!(!(inside && slots[place].is_some_and(|(held, _)| held == row))),
    }
}
