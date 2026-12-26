//! カーソルの DIB の並びと、白黒の面の、任意の大きさと位置についての性質。Windows 実機との照合は guest/cursor8.c・guest/rescursor.c・guest/iconinfo.c の縦断試験。

use sake_gdi32_core::surface::{Depth, Layout};
use sake_geom::{Point, Size};

use super::{INFO_LEN, image_parts, packed_plane, plane_bit};

/// 白黒と 16 色と 256 色のどの大きさのカーソルの DIB でも、色表と二つの面は見出しの後に重ならず隙間なく並び、長さは色の数と行の幅で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn cursor_image_parts() {
    let (width, height): (u8, u8) = (kani::any(), kani::any());
    let depths = [Depth::Indexed1, Depth::Indexed4, Depth::Indexed8];
    let which: usize = kani::any();
    kani::assume(which < depths.len());
    let depth = depths[which];
    let (width, height) = (i32::from(width), i32::from(height));
    let (Some(xor), Some(mask)) = (Layout::new(Size { width, height }, depth), Layout::new(Size { width, height }, Depth::Indexed1)) else {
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

/// 面の中の画素は、面の長さ (2 バイトへ揃えた行の長さ × 高さ) の中のバイトにあり、同じバイトの同じビットを読む二つの画素は同じ画素。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_plane_bit() {
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    kani::assume(width > 0 && width <= 256 && height > 0 && height <= 256);
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    let (u, v): (u32, u32) = (kani::any(), kani::any());
    kani::assume(x < width && u < width && y < height && v < height);
    let (at, shift) = plane_bit(width, Point { x, y });
    let row = width.div_ceil(16) * 2;
    assert!(at < row * height && at / row == y && shift < 8);
    assert!(at % 2 != 1 || x % 16 >= 8);
    if plane_bit(width, Point { x: u, y: v }) == (at, shift) {
        assert!((u, v) == (x, y));
    }
}

/// 詰めた面のどの画素も、元の画素が 0 でなければ 1、0 なら 0 で、行の数も戻る。
#[kani::proof]
#[kani::unwind(19)]
fn user_icon_plane_packs() {
    let pixels: [u32; 18] = kani::any();
    let plane = packed_plane(&pixels, Size { width: 9, height: 2 });
    assert!(plane.len() == 4);
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    kani::assume(x < 9 && y < 2);
    let (at, shift) = plane_bit(9, Point { x, y });
    let lit = plane[usize::try_from(at).unwrap()] >> shift & 1 == 1;
    assert!(lit == (pixels[usize::try_from(y * 9 + x).unwrap()] != 0));
}
