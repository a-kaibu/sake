//! SystemParametersInfoA の証明。

use super::{AnimationShape, animation_shape};

/// SPI_GETANIMATION は cbSize 8 で uiParam 8 のときだけ書いて TRUE、cbSize 8 で uiParam が他なら iMinAnimate を 0 にし、
/// cbSize が他なら何も書かない。
#[kani::proof]
#[kani::unwind(1)]
fn user_animation_shape() {
    let param: u32 = kani::any();
    let size: u32 = kani::any();
    match animation_shape(param, size) {
        AnimationShape::Filled => assert!(param == 8 && size == 8),
        AnimationShape::Zeroed => assert!(param != 8 && size == 8),
        AnimationShape::Refused => assert!(size != 8),
    }
}
