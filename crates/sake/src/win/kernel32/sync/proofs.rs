//! InitializeCriticalSectionAndSpinCount が SpinCount に置く値 (`given_spin`) の全ての u32 についての性質。
//! 構造体の他の欄と Windows 実機との照合は guest/spincount.c の縦断試験。

use super::{DEFAULT_SPIN, SPIN_BITS, given_spin};

#[kani::proof]
#[kani::unwind(1)]
fn given_spin_bits() {
    let spin: u32 = kani::any();
    let value = given_spin(spin);
    // 上位 8 ビットは落とし、残りが 0 なら既定の印と回数。
    if spin & SPIN_BITS == 0 {
        assert_eq!(value, DEFAULT_SPIN);
    } else {
        assert_eq!(value, spin & 0x00FF_FFFF);
    }
    assert!(value != 0);
}
