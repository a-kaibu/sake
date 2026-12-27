//! アルファの転送の証明。

use super::{Extents, Sizes, covered, faded, nearest_index, scaled};
use sake_geom::Size;

/// 大きさの読み方: 任意の四つの大きさで、負があれば Negative、無くて 0 があれば Empty、他は Full。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_blend_sizes() {
    let [a, b, c, d]: [i32; 4] = kani::any();
    let got = Extents { target: Size { width: a, height: b }, source: Size { width: c, height: d } }.sizes();
    assert_eq!(got == Sizes::Negative, a < 0 || b < 0 || c < 0 || d < 0);
    assert_eq!(got == Sizes::Full, a > 0 && b > 0 && c > 0 && d > 0);
}

/// 一つのチャンネル: 任意の二つの値と定数で、混ぜた値は二つの間にあり、定数 0 は転送先、255 は転送元。縮めた値は元の値を超えない。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_blend_channels() {
    let (source, target, constant): (u8, u8, u8) = kani::any();
    let mixed = faded(source, target, constant);
    assert!(mixed >= source.min(target) && mixed <= source.max(target));
    assert!(constant != 0 || mixed == target);
    assert!(constant != 255 || mixed == source);
    assert!(scaled(source, constant) <= u32::from(source));
}

/// 画素ごとのアルファ: 定数 255 なら、アルファ 0 の画素は転送先のまま、アルファ 255 の画素は転送元。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_blend_pixel() {
    let (source, target): ([u8; 4], [u8; 4]) = kani::any();
    let opaque = [source[0], source[1], source[2], 255];
    let clear = [source[0], source[1], source[2], 0];
    assert_eq!(covered(opaque, target, 255), opaque);
    assert_eq!(covered(clear, target, 255), target);
    assert_eq!(covered(source, target, 0), target);
}

/// 伸縮の番号: 255 までの任意の大きさで、選んだ番号は転送元の中にあり、同じ大きさなら同じ番号。
#[kani::proof]
#[kani::unwind(1)]
#[kani::solver(cadical)]
fn gdi_blend_nearest() {
    let (at, wide, from): (u8, u8, u8) = kani::any();
    kani::assume(at < wide && from > 0);
    let index = nearest_index(u32::from(at), u32::from(wide), u32::from(from));
    assert!(index < u64::from(from));
    assert!(wide != from || index == u64::from(at));
}
