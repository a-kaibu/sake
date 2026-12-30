//! 面の Lock・パレット・転送・付け外しの証明。

use crate::ddraw::faces::SurfaceVersion;
use crate::ddraw::proofs::any_surface;
use sake_raster::surface::plane::{Format, Rect};
use sake_raster::surface::proofs::any_color;

/// Lock の矩形: 全ての 32 ビットの矩形で、受けるのは面の中にあって裏返しでないものだけ。左上の角はどれも面の中にある。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_lock_rectangles() {
    let area = kani::any::<Rect>();
    let full = Rect { left: 0, top: 0, right: kani::any(), bottom: kani::any() };
    kani::assume(full.right > 0 && full.bottom > 0);
    let inside = |x: i32, y: i32| 0 <= x && x <= full.right && 0 <= y && y <= full.bottom;
    let expected = inside(area.left, area.top) && inside(area.right, area.bottom) && area.left <= area.right && area.top <= area.bottom;
    assert_eq!(crate::ddraw::lock::lockable(area, full), expected);
}

/// 転送の写し方: 色と、色でない代表の形式の全ての組と、置き場所・矩形・効果の全ての組で、CPU の写しとまとまりの写しと、変換の無い表示装置の写しは、
/// 一画素のバイト数の同じ面の間だけにある。変換は、転送元と転送先の形式のもの。
#[kani::proof]
#[kani::unwind(18)]
fn ddraw_ways_keep_the_pixel_size() {
    use crate::ddraw::between::{Fold, Shape, Side, Way, way, window};
    use sake_raster::surface::tint::Tint;
    let (onto, from) = (Side::any(), Side::any());
    let shape = Shape { level: kani::any(), whole: kani::any(), aligned: kani::any(), keyed: kani::any(), mirrored: kani::any(), fold: match kani::any::<u8>() { 0 => Fold::Apart, 1 => Fold::Over, _other => Fold::Other } };
    match way(&onto, &from, shape) {
        Ok(Way::Pixels) => assert_eq!(onto.format, from.format),
        Ok(Way::Units) => assert!(onto.format == from.format && shape.level && !shape.keyed && !shape.mirrored),
        Ok(Way::Device { means: _, tint: None }) => assert_eq!(onto.format.bytes(), from.format.bytes()),
        Ok(Way::Device { means: _, tint }) => assert_eq!(tint, Tint::new(from.format, onto.format)),
        Ok(Way::Window { .. } | Way::Nothing) => panic!("面への転送が主面の写し方になった"),
        Err(_) => {}
    }
    // 主面への写し方は、いつもウィンドウの 32 ビットの画素を書くか、何も書かない。
    match window(&from, shape) {
        Ok(Way::Window { tint: None, .. }) => assert_eq!(from.format, Format::Rgb32),
        Ok(Way::Window { .. } | Way::Nothing) => assert!(!shape.keyed),
        Ok(Way::Pixels | Way::Units | Way::Device { .. }) => panic!("主面への転送が面の写し方になった"),
        Err(_) => {}
    }
}

/// Lock の旗: 任意の旗で、断るのは測った八つの旗のほかのビットがあるときだけ。
#[kani::proof]
#[kani::unwind(9)]
fn ddraw_lock_flags() {
    const TAKEN: [u32; 8] = [0, 4, 5, 11, 12, 13, 14, 16];
    let (flags, bit): (u32, u32) = kani::any();
    kani::assume(bit < 32);
    // 受けない旗のビットが一つでもあれば断る。
    if flags >> bit & 1 == 1 && !TAKEN.contains(&bit) {
        assert!(!crate::ddraw::lock::lock_flags(flags));
    }
    // 受ける八つの旗のどの組も受ける。
    let mut set = 0u32;
    for at in TAKEN {
        set |= flags & 1 << at;
    }
    assert!(crate::ddraw::lock::lock_flags(set));
}

/// SetColorKey の旗: 任意の旗で、受けるのは転送元のキー (8) と、範囲の印 (1) を足したものだけ。知らない旗は転送先のキーより先に断る。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_color_key_flags() {
    let flags: u32 = kani::any();
    let expected = match flags {
        8 | 9 => None,
        0 | 1 | 0x20.. => Some(0x8007_0057),
        _ => Some(0x8876_00dc),
    };
    assert_eq!(crate::ddraw::palettes::key_flags(flags), expected);
}

/// 付いている面の照合: 任意の性質の二つの組で、当たるのは、求めたビットが一つはあり、その全てを面が持つときだけ。
#[kani::proof]
#[kani::unwind(33)]
fn ddraw_attachments_hold_every_asked_bit() {
    use crate::ddraw::desc::Caps2;
    let has: [u32; 4] = kani::any();
    let asked: [u32; 4] = kani::any();
    let of = |[caps, caps2, caps3, caps4]: [u32; 4]| Caps2 { caps, caps2, caps3, caps4 };
    let answer = of(has).answers(of(asked));
    let (word, bit): (usize, u32) = (kani::any(), kani::any());
    kani::assume(word < 4 && bit < 32);
    let (wants, holds) = (asked[word] >> bit & 1 == 1, has[word] >> bit & 1 == 1);
    // 求めたのに無いビットが一つでもあれば当たらない。
    assert!(!(answer && wants && !holds));
    assert!(!(answer && asked == [0; 4]));
    if !answer && asked != [0; 4] {
        assert!((0..4).any(|at| asked[at] & !has[at] != 0));
    }
}
