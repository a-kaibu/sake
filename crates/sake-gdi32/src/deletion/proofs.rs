//! オブジェクトを消すときの答えの証明。

use super::{Deletion, deletion};
use crate::cases::Gdi32Case;
use crate::colorref::ColorRef;
use crate::{Bitmap, Brush, Hgdi, Life, Object};
use crate::colorspace::ColorSpace;
use crate::pen::Pen;
use crate::text::font::{FACE_LEN, Font};

/// 消すときの答え: ペン・フォント・色空間・ブラシ・パレット・1×1 のビットマップと無いハンドルの、標準か・選んであるか・消したかの全ての組。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_deletion() {
    let (stock, in_use, dead): (bool, bool, bool) = kani::any();
    let life = if dead { Life::Deleted } else { Life::Live };
    let kind: u8 = kani::any();
    let object = match kind {
        0 => Some(Object::Pen(Pen { style: 0, width: 0, color: ColorRef::new(kani::any()), ext: false, user: sake_raster::gdi::styled::UserRuns::NONE })),
        1 => Some(Object::ColorSpace(ColorSpace::STANDARD, life)),
        2 => Some(Object::Brush(Brush::Solid(ColorRef::new(kani::any())))),
        3 => Some(Object::Palette(Vec::new(), crate::PaletteOrigin::Listed)),
        4 => Some(Object::Bitmap(Bitmap::Default, in_use.then_some(Hgdi(kani::any())))),
        5 => Some(Object::Font(Box::new(Font::stock_font([0; 7], [0; FACE_LEN])), life)),
        _ => None,
    };
    let answer = deletion(object.as_ref(), stock, in_use);
    let want = match kind {
        _ if stock => Deletion::Untouched,
        0 | 2 | 4 if in_use => Deletion::Doom,
        1 if dead || in_use => Deletion::Missing,
        5 if dead && in_use => Deletion::Untouched,
        5 if dead => Deletion::Missing,
        1 | 5 => Deletion::Keep,
        3 if in_use => Deletion::Refuse(Gdi32Case::PaletteSelectedInDc),
        0 | 2 | 3 | 4 => Deletion::Remove,
        _ => Deletion::Missing,
    };
    assert_eq!(answer, want);
    std::mem::forget(object);
}
