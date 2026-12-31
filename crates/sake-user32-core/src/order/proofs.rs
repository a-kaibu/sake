//! 子の SetWindowPos の形と長方形の Kani の検証。

use sake_raster::geom::Rect;

use super::{Arrangement, Asked, Slot, apart, arrangement, covers};

#[kani::proof]
#[kani::unwind(1)]
fn user_child_reorder_edge() {
    let (after, flags): (u32, u32) = (kani::any(), kani::any());
    match arrangement(Asked { after, flags }, |word| word) {
        Some(Arrangement::Reorder(slot)) => {
            assert_eq!(flags, 0x13);
            assert_eq!(slot, match after { 0 => Slot::Top, 1 => Slot::Bottom, other => Slot::Under(other) });
        }
        Some(Arrangement::Reveal) => assert!(after == 0 && flags == 0x57),
        Some(Arrangement::RaiseReveal) => assert!(after == 0 && flags == 0x53),
        Some(Arrangement::Raise) => assert!(after == 0 && flags == 3),
        Some(Arrangement::Sink) => assert!(after == 1 && flags == 3),
        Some(Arrangement::Conceal) => assert!(after == 0 && flags == 0x97),
        Some(Arrangement::Place) => assert!(flags == 0x14 || flags == 0x04),
        Some(Arrangement::PlaceRaised) => assert!(after == 0 && flags == 0),
        Some(Arrangement::Size) => assert!(after == 0 && flags == 0x16),
        None => {
            assert!(flags != 0x13 && flags != 0x14 && flags != 0x04 && (after > 1 || flags != 3));
            assert!(after != 0 || flags != 0x97 && flags != 0x57 && flags != 0x53 && flags != 0x16 && flags != 0);
        }
    }
}

/// 含むのは、`under` の中のどの点も `over` の中にあるとき。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_covers() {
    let any = || Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let (over, under): (Rect<i32>, Rect<i32>) = (any(), any());
    let (x, y): (i32, i32) = (kani::any(), kani::any());
    let within = |rect: Rect<i32>| rect.left <= x && x < rect.right && rect.top <= y && y < rect.bottom;
    assert!(!covers(over, under) || !within(under) || within(over));
    assert!(!apart(over, under) || !within(under) || !within(over));
    if under.left == over.left && under.top == over.top && under.right == over.right && under.bottom == over.bottom {
        assert!(covers(over, under));
    }
}
