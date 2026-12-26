use super::{ALIGNMENT, Heap};

/// どの長さでも、塊の長さは頼み以上で最小の 0 でない倍数。表せないときだけ無い。
#[kani::proof]
fn rounded_is_the_smallest_multiple() {
    let size: u64 = kani::any();
    match Heap::rounded(size) {
        Some(rounded) => {
            assert!(rounded >= size && rounded >= ALIGNMENT);
            assert_eq!(rounded % ALIGNMENT, 0);
            assert!(rounded - size.max(1) < ALIGNMENT);
        }
        None => assert!(size > u64::MAX - (ALIGNMENT - 1)),
    }
}
