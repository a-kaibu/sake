//! 補間の値の性質。Windows 実機との照合は guest/wicscaler.c。

use sake_image::Interpolation;

use super::interpolation;

/// 全ての値で: 0 から 4 は互いに違う補間、0x7ffffffd からは面積の平均、間は断る。
#[kani::proof]
fn wic_interpolation_modes() {
    let (mode, other): (u32, u32) = kani::any();
    let known = mode < 5 || mode >= 0x7FFF_FFFD;
    assert_eq!(interpolation(mode).is_ok(), known);
    if mode >= 0x7FFF_FFFD {
        assert_eq!(interpolation(mode), Ok(Interpolation::Fant));
    }
    if mode < 5 && other < 5 {
        assert_eq!(interpolation(mode) == interpolation(other), mode == other);
    }
}
