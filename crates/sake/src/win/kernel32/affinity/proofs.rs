//! スレッドを走らせる CPU ([`Placement`]) の性質。Windows 実機との照合は guest/affinity.c・guest/idealproc.c・guest/idealmove.c の縦断試験。

use super::{MAXIMUM_PROCESSORS, PROCESSORS, Placement};

/// どのマスクと番号の組を与えても、望みの CPU はいつもマスクの中にあり、拒んだ呼び出しは何も変えない。
#[kani::proof]
#[kani::unwind(2)]
fn affinity_placement() {
    let mut placement = Placement::START;
    let (first, chosen): (u32, u32) = (kani::any(), kani::any());
    let _ = placement.confine(first);
    let _ = placement.prefer(chosen);
    assert!(placement.allows(placement.ideal));

    let before = placement;
    let mask: u32 = kani::any();
    match placement.confine(mask) {
        None => {
            assert!(mask == 0 || mask > PROCESSORS);
            assert_eq!(placement, before);
        }
        Some(previous) => {
            assert!(mask != 0 && mask <= PROCESSORS);
            assert_eq!(previous, u32::from(before.mask));
            assert_eq!(u32::from(placement.mask), mask);
            assert!(placement.allows(placement.ideal));
            if placement.allows(before.ideal) {
                assert_eq!(placement.ideal, before.ideal);
            } else {
                assert_eq!(placement.ideal, Placement { mask: placement.mask, ideal: before.ideal }.nearest());
            }
        }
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
            let allowed = processor < 32 && (u32::from(before.mask) >> processor) & 1 == 1;
            assert_eq!(u32::from(placement.ideal), if allowed { processor } else { previous });
            assert_eq!(placement.mask, before.mask);
        }
    }
}
