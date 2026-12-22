//! 色を重ねる式の、全ての値についての性質。

use super::{Deep, deep, laid_carrying, laid_over, scaled};
use crate::win::gdiplus::image::format::PixelFormat;

/// 描ける並びはどれも、画素の大きさのとおりの持ち方で混ぜる。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_mixing_depths() {
    let format: PixelFormat = kani::any();
    kani::assume(format.paints());
    assert!((deep(format) == Deep::Indexed) == format.indexed());
    assert!((deep(format) == Deep::Wide) == (format.bits() > 32));
    assert!((deep(format) == Deep::Coarse) == matches!(format, PixelFormat::Rgb555 | PixelFormat::Rgb565));
}

/// 透明な色は下の色を変えず、不透明な色は下の色によらず、色の値が不透明度を超えなければ、二つの重ね方は同じで元の不透明度を下回らない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_laid_colors() {
    let (value, alpha, under, below): (u8, u8, u8, u8) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(value <= alpha && under <= below);
    let source = u32::from_le_bytes([value, 0, 0, alpha]);
    let ground = u32::from_le_bytes([under, 0, 0, below]);
    let laid = laid_over(source, ground);
    assert!(laid == laid_carrying(source, ground));
    let [color, _, _, cover] = laid.to_le_bytes();
    assert!(color <= cover && cover >= alpha);
    assert!(alpha != 0 || laid == ground);
    assert!(alpha != 255 || laid == source);
}

/// 0 から 1.0 (8192) の割合を掛けた値は元の値以下で、1.0 を掛けても変わらない。
#[kani::proof]
#[kani::unwind(5)]
fn gdiplus_deep_products() {
    let (value, part): (u16, u16) = (kani::any(), kani::any());
    kani::assume(value <= 8192 && part <= 8192);
    assert!(scaled(value, part) <= value && scaled(value, 8192) == value && scaled(value, 0) == 0);
}
