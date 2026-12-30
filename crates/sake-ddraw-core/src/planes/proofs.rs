//! 持ち主と色表の証明。

use sake_raster::surface::proofs::any_color;

/// 参照を持たない持ち主が手放しても、本体の参照の数はどの値でも変わらない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_copies_hold_nothing() {
    let (refs, face): (u32, u32) = kani::any();
    let owner = super::Owner::borrowed(face);
    assert_eq!(owner.face, face);
    assert_eq!(crate::sizes::dropped(crate::sizes::Refs(refs), owner.refs), Some(refs));
}

/// 色表と面: 作れる色表の全ての深さと全ての形式で、付けられるのは 8 ビットの面と 256 色の色表だけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_palettes_fit_indexed_surfaces() {
    let format = any_color();
    let depth = [0x100, 0x200, 0x1, 0x4][usize::from(kani::any::<u8>() & 3)];
    let caps = depth | (kani::any::<u32>() & 0x42);
    assert_eq!(super::Palette::fits(caps, format), depth == 0x4 && format.bytes() == 1);
}
