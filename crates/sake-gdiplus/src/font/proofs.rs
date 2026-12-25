//! フォントの大きさと単位の、全ての値についての性質。

use super::{Font, is_emboldened, is_restyled};
use sake_vector::real::Real;

/// 受け取るのは、0 以下でない大きさ (NaN も) と 0・2 から 6 の単位だけで、値はそのまま残る。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_font_sizes() {
    let (family, style, unit): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let bits: u32 = kani::any();
    let nan = bits & 0x7fff_ffff > 0x7f80_0000;
    let positive = bits != 0 && bits < 0x8000_0000;
    match Font::of(family, Real::from_bits(bits), style, unit) {
        Some(font) => assert!((nan || positive) && matches!(unit, 0 | 2..=6) && font.family == family && font.size.bits() == bits && font.style == style && font.unit == unit),
        None => assert!(!(nan || positive) || unit == 1 || unit > 6),
    }
}

/// 普通の書式はどの面も変えず、線を引く書式はどの面も変える。太字の面は太らせず、斜体の面は斜体の書式で傾けない。
#[kani::proof]
#[kani::unwind(1)]
fn gdiplus_font_decorations() {
    let (style, selection, weight): (u32, u16, u16) = (kani::any(), kani::any(), kani::any());
    let changed = is_restyled(style, selection, weight);
    let (bold, italic, lined) = (style & 1 != 0, style & 2 != 0, style & 12 != 0);
    let (bold_face, italic_face) = (selection & 0x20 != 0, selection & 1 != 0);
    if lined {
        assert!(changed);
    } else if !bold {
        assert!(changed == (italic && !italic_face));
    }
    if !bold || bold_face || (italic_face && !italic) {
        assert!(!is_emboldened(style, selection, weight));
    }
}
