//! 補間の値の性質。Windows 実機との照合は guest/wicscaler.c。

use sake_image::{Interpolation, Refused, ScaleRefused};

use super::{interpolation, scaler_case};
use crate::win::windowscodecs::objects::Halt;

/// 全ての値で: 0 から 4 は互いに違う補間、0x7ffffffd からは面積の平均、間は断る。
#[kani::proof]
#[kani::unwind(1)]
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

/// 計算を作れない訳のうち、扱わない変換はどれも実行を止める。
#[kani::proof]
#[kani::unwind(1)]
fn wic_scaler_refusals_stop() {
    let refused = match kani::any::<u8>() % 3 {
        0 => ScaleRefused::FloatAnswer,
        1 => ScaleRefused::Extent,
        _ => ScaleRefused::Conversion(Refused::Cmyk),
    };
    assert!(matches!(scaler_case("", refused), Halt::End(_)));
}
