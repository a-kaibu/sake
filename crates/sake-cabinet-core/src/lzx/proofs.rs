//! [`super`] の証明。

use super::{footer, slots};

/// 位置の区分の幅を足すと、ちょうど窓の大きさになる。
#[kani::proof]
#[kani::unwind(52)]
fn the_slots_sum_to_the_window() {
    let bits: u32 = kani::any();
    let Some(count) = slots(bits) else {
        assert!(!(15..=21).contains(&bits));
        return;
    };
    let mut sum = 0_u32;
    for slot in 0..count {
        sum += 1 << footer(slot);
    }
    assert!(sum == 1 << bits);
}
