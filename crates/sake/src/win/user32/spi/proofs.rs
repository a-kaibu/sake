//! SystemParametersInfoA の答えの分け方 (スクリーンセーバーの設定と ANIMATIONINFO)。

use super::{AnimationShape, animation_shape};
use crate::win::cases::User32Case;

/// スクリーンセーバーの設定の操作 (0x10・0x11) は測った引数だけを受け、読む・断る・受けるを引数だけで決める。任意の引数。
#[kani::proof]
#[kani::unwind(1)]
fn user_saver() {
    use crate::win::user32::spi::{Saver, saver};
    let (action, param, null, flags): (u32, u32, bool, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    match saver(action, param, null, flags) {
        Ok(None) => assert!(action != 0x10 && action != 0x11),
        Ok(Some(Saver::Read)) => assert!(action == 0x10 && param == 0 && !null && flags <= 3),
        Ok(Some(Saver::NoPlace)) => assert!(action == 0x10 && param == 0 && null && flags == 0),
        Ok(Some(Saver::Accepted)) => assert!(action == 0x11 && param <= 1 && (flags == 0 || flags == 2)),
        Ok(Some(Saver::Refused)) => assert!(action == 0x11 && param == 5 && (flags == 0 || flags == 2)),
        Err(User32Case::UnmeasuredUiParam) => assert!((action == 0x10 && param != 0) || (action == 0x11 && param > 1 && param != 5)),
        Err(case) => {
            assert!(case == User32Case::UnmeasuredWinIni);
            assert!((action == 0x10 && (flags > 3 || (null && flags != 0))) || (action == 0x11 && flags & !2 != 0));
        }
    }
}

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
