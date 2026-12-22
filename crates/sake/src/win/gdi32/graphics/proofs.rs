//! 描画の形の規則。DC の検索は範囲外。

use super::{GraphicsStep, graphics_step};
use crate::win::cases::Gdi32Case;

/// SetGraphicsMode の形: GM_COMPATIBLE は通し、GM_ADVANCED は拒み、他は範囲の外。任意の形。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_graphics_step() {
    let mode: u32 = kani::any();
    let expected = match mode {
        1 => Ok(GraphicsStep::Compatible),
        2 => Err(Gdi32Case::AdvancedGraphics),
        _ => Ok(GraphicsStep::OutOfRange),
    };
    assert_eq!(graphics_step(mode), expected);
}
