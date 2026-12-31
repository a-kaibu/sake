//! 面の Lock・パレット・転送・付け外しの証明。

use sake_raster::surface::plane::{Format, Rect};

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

