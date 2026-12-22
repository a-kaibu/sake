//! 特別な値の Kani の証明。

use super::{special, widened};

/// 特別な値は二つの幅の間で変わらず、どちらの側でも同じ値だけが特別である。
#[kani::proof]
#[kani::unwind(1)]
fn special_values_survive_both_ways() {
    let (wide, thin): (u32, u16) = kani::any();
    match special(wide) {
        Some(value) => assert!(widened(value) == Some(wide)),
        None => assert!(wide >= 0x100 && wide <= 0xFFFF_FF00),
    }
    match widened(thin) {
        Some(value) => assert!(special(value) == Some(thin)),
        None => assert!((0x100..=0xFF00).contains(&thin)),
    }
}
