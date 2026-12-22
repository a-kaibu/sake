//! オブジェクトを消すときの答えの証明。

use super::{Deletion, deletion};
use crate::win::cases::Gdi32Case;
use crate::win::gdi32::colorref::ColorRef;
use crate::win::gdi32::{Bitmap, Brush, Hgdi, Life, Object};
use crate::win::gdi32::colorspace::ColorSpace;
use crate::win::gdi32::pen::Pen;
use crate::win::gdi32::text::font::{FACE_LEN, Font};

/// 消すときの答え: ペン・フォント・色空間・ブラシ・パレット・1×1 のビットマップと無いハンドルの、標準か・選んであるか・消したかの全ての組。
#[kani::proof]
#[kani::unwind(5)]
fn gdi_deletion() {
    let (stock, in_use, dead, held): (bool, bool, bool, bool) = kani::any();
    let life = if dead { Life::Deleted } else { Life::Live };
    let kind: u8 = kani::any();
    let object = match kind {
        0 => Some(Object::Pen(Pen { style: 0, width: 0, color: ColorRef(kani::any()), ext: false }, life)),
        1 => Some(Object::ColorSpace(ColorSpace::STANDARD, life)),
        2 => Some(Object::Brush(Brush::Solid(ColorRef(kani::any())))),
        3 => Some(Object::Palette(Vec::new())),
        4 => Some(Object::Bitmap(Bitmap::Default, held.then_some(Hgdi(kani::any())))),
        5 => Some(Object::Font(Font::stock_font([0; 7], [0; FACE_LEN]), life)),
        _ => None,
    };
    let answer = deletion(object.as_ref(), stock, in_use);
    let want = match kind {
        _ if stock => Deletion::Untouched,
        0 if dead => Deletion::Missing,
        0 if in_use => Deletion::Keep,
        1 if dead || in_use => Deletion::Missing,
        5 if dead => Deletion::Missing,
        1 | 5 => Deletion::Keep,
        2 if in_use => Deletion::Refuse(Gdi32Case::BrushSelectedInDc),
        3 if in_use => Deletion::Refuse(Gdi32Case::PaletteSelectedInDc),
        4 if held => Deletion::Refuse(Gdi32Case::BitmapSelectedInDc),
        0 | 2 | 3 | 4 => Deletion::Remove,
        _ => Deletion::Missing,
    };
    assert_eq!(answer, want);
    std::mem::forget(object);
}
