//! GetIconInfo が読む白黒の面の、任意の大きさと位置についての性質。

use super::{packed_plane, plane_bit};

/// 面の中の画素は、面の長さ (2 バイトへ揃えた行の長さ × 高さ) の中のバイトにあり、同じバイトの同じビットを読む二つの画素は同じ画素。
#[kani::proof]
#[kani::unwind(1)]
fn user_icon_plane_bit() {
    let (width, height): (u32, u32) = (kani::any(), kani::any());
    kani::assume(width > 0 && width <= 256 && height > 0 && height <= 256);
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    let (u, v): (u32, u32) = (kani::any(), kani::any());
    kani::assume(x < width && u < width && y < height && v < height);
    let (at, shift) = plane_bit(width, x, y);
    let row = width.div_ceil(16) * 2;
    assert!(at < row * height && at / row == y && shift < 8);
    assert!(at % 2 != 1 || x % 16 >= 8);
    if plane_bit(width, u, v) == (at, shift) {
        assert!((u, v) == (x, y));
    }
}

/// 詰めた面のどの画素も、元の画素が 0 でなければ 1、0 なら 0 で、行の数も戻る。
#[kani::proof]
#[kani::unwind(19)]
fn user_icon_plane_packs() {
    let pixels: [u32; 18] = kani::any();
    let plane = packed_plane(&pixels, (9, 2));
    assert!(plane.len() == 4);
    let (x, y): (u32, u32) = (kani::any(), kani::any());
    kani::assume(x < 9 && y < 2);
    let (at, shift) = plane_bit(9, x, y);
    let lit = plane[usize::try_from(at).unwrap()] >> shift & 1 == 1;
    assert!(lit == (pixels[usize::try_from(y * 9 + x).unwrap()] != 0));
}
