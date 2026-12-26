//! 端の余白の証明。

use super::{Height, margin};

/// 端の余白は、行の高さの 128 分の 1 の二度の丸めの分しか離れず、0 は 0 のままなこと (幅と高さは 8 ビット)。
#[kani::proof]
#[kani::unwind(1)]
fn usp10_edges_stay_beside_zero() {
    let (side, height): (i8, u8) = (kani::any(), kani::any());
    kani::assume(height != 0);
    let (side, height) = (i32::from(side), i32::from(height));
    let Some(found) = margin(side, Height(height)) else { unreachable!("8 ビットの値は収まる") };
    assert!(found.abs_diff(side) <= (height.unsigned_abs() * 3 / 2 + 192) / 128);
    assert!(side != 0 || found == 0);
}
