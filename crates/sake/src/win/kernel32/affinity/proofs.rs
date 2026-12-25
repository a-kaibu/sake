//! スレッドを走らせる CPU ([`Placement`]) とマスク ([`Mask`]) の性質。
//!
//! Windows 実機との照合は guest/affinity.c・guest/idealproc.c・guest/idealmove.c・guest/kernmisc.c の縦断試験。

use super::{MAXIMUM_PROCESSORS, Mask, PROCESSORS, Placement};




/// 任意のマスク。
fn any_mask() -> Mask {
    let mask = Mask::of(kani::any());
    kani::assume(mask.is_some());
    mask.unwrap()
}

/// どのマスクと番号の組を与えても、望みの CPU はいつもマスクの中にあり、拒んだ番号は何も変えない。
#[kani::proof]
#[kani::unwind(2)]
fn affinity_placement() {
    let value: u32 = kani::any();
    match Mask::of(value) {
        None => assert!(value == 0 || value > PROCESSORS),
        Some(mask) => assert!(value != 0 && value <= PROCESSORS && mask.value() == value),
    }
    let (one, other) = (any_mask(), any_mask());
    match one.shared(other) {
        None => assert_eq!(one.value() & other.value(), 0),
        Some(mask) => assert_eq!(mask.value(), one.value() & other.value()),
    }

    let mut placement = Placement::START;
    placement.confine(any_mask());
    let _ = placement.prefer(kani::any());
    assert!(placement.allows(placement.ideal));

    let before = placement;
    let mask = any_mask();
    assert_eq!(placement.confine(mask), before.mask());
    assert_eq!(placement.mask(), mask);
    assert!(placement.allows(placement.ideal));
    if placement.allows(before.ideal) {
        assert_eq!(placement.ideal, before.ideal);
    } else {
        assert_eq!(placement.ideal, Placement { mask, ideal: before.ideal }.nearest());
    }

    let before = placement;
    let processor: u32 = kani::any();
    match placement.prefer(processor) {
        None => {
            assert!(processor > MAXIMUM_PROCESSORS);
            assert_eq!(placement, before);
        }
        Some(previous) => {
            assert!(processor <= MAXIMUM_PROCESSORS);
            assert_eq!(previous, u32::from(before.ideal));
            let allowed = processor < 32 && (before.mask().value() >> processor) & 1 == 1;
            assert_eq!(u32::from(placement.ideal), if allowed { processor } else { previous });
            assert_eq!(placement.mask(), before.mask());
        }
    }
}
