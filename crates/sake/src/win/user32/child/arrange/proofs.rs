//! 子の SetWindowPos の形の Kani の検証。

use super::{Arrangement, Hwnd, Slot, arrangement};

#[kani::proof]
#[kani::unwind(1)]
fn user_child_reorder_edge() {
    let (after, flags): (u32, u32) = (kani::any(), kani::any());
    match arrangement(after, flags) {
        Some(Arrangement::Reorder(slot)) => {
            assert_eq!(flags, 0x13);
            assert_eq!(slot, match after { 0 => Slot::Top, 1 => Slot::Bottom, other => Slot::Under(Hwnd(other)) });
        }
        Some(Arrangement::Reveal) => assert!(after == 0 && flags == 0x57),
        Some(Arrangement::Place) => assert!(after == 0 && flags == 0x14),
        Some(Arrangement::Size) => assert!(after == 0 && flags == 0x16),
        None => assert!(flags != 0x13 && (after != 0 || flags != 0x57 && flags != 0x14 && flags != 0x16)),
    }
}
