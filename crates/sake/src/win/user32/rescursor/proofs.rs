//! UTF-16 の資源の名前の一語 (`ascii_unit`) とカーソルの像の並び (`image_parts`) の性質。Windows 実機との照合は guest/findresw.c・
//! guest/cursor8.c・guest/rescursor.c の縦断試験。

use super::ascii_unit;

/// 0x80 より小さい語だけをそのバイトにし、他の全ての語は断る。
#[kani::proof]
#[kani::unwind(1)]
fn resource_wide_ascii_units() {
    let unit: u16 = kani::any();
    match ascii_unit(unit) {
        Some(byte) => assert!(unit < 0x80 && u16::from(byte) == unit),
        None => assert!(unit >= 0x80),
    }
}

/// 白黒と 16 色と 256 色のどの大きさのカーソルの DIB でも、色表と二つの面は見出しの後に重ならず隙間なく並び、長さは色の数と行の幅で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn cursor_image_parts() {
    use super::{INFO_LEN, image_parts};
    use crate::win::gdi32::surface::{Depth, Layout};
    let (width, height): (u8, u8) = (kani::any(), kani::any());
    let depths = [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8];
    let which: usize = kani::any();
    kani::assume(which < depths.len());
    let depth = depths[which];
    let (width, height) = (i32::from(width), i32::from(height));
    let (Some(xor), Some(mask)) = (Layout::new(width, height, depth), Layout::new(width, height, Depth::Indexed1)) else {
        assert!(width == 0 || height == 0);
        return;
    };
    let parts = image_parts(xor, mask);
    assert_eq!(parts.table.start, INFO_LEN);
    assert_eq!(parts.table.len(), 4usize << [1, 4, 8][which]);
    assert_eq!(parts.xor.start, parts.table.end);
    assert_eq!(parts.xor.len(), usize::try_from(xor.bytes()).unwrap());
    assert_eq!(parts.and.start, parts.xor.end);
    assert_eq!(parts.and.len(), usize::try_from(mask.bytes()).unwrap());
}
