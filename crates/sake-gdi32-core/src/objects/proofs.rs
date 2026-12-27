//! 消すときの答えの証明。

use super::{Deletion, Kind, Life, Standing, deletion};
use crate::cases::Gdi32Case;

/// 消すときの答え: ペン・フォント・色空間・ブラシ・パレット・ビットマップと無いハンドルの、標準か・選んであるか・消したかの全ての組。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_deletion() {
    let (stock, in_use, dead): (bool, bool, bool) = kani::any();
    let life = if dead { Life::Deleted } else { Life::Live };
    let which: u8 = kani::any();
    let kind = match which {
        0 => Some(Kind::Pen),
        1 => Some(Kind::ColorSpace(life)),
        2 => Some(Kind::Brush),
        3 => Some(Kind::Palette),
        4 => Some(Kind::Bitmap),
        5 => Some(Kind::Font(life)),
        _ => None,
    };
    let want = match which {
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
    assert_eq!(deletion(kind, Standing { stock, in_use }), want);
}
