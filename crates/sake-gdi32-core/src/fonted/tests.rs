//! DC の無い表にはフォントが無いことと、MS ゴシックの面の値。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;

use super::{Fonted, default_font, fonted, sans_serif, machine, memfont, memfont_halt, own_face, raster, smooth_of, system_face};
use crate::advances::{Reading, Shape};
use crate::lettering::tests::Bare;
use crate::smooth::{Smooth, Unsmooth};
use crate::typeface::metrics::{self, MemfontError};
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{Asked, find};
use crate::typeface::tests::logical;

proptest! {
    /// DC でないハンドルは、どの種類のフォントも持たず、字の作り方も決まらない。
    #[test]
    fn a_dc_less_table_has_no_font(live: u32, dc: u32) {
        let fonts = Bare(live);
        prop_assert!(memfont(&fonts, dc).is_none() && system_face(&fonts, dc).is_none() && raster(&fonts, dc).is_none());
        prop_assert!(matches!(own_face(&fonts, dc), Ok(None)));
        prop_assert!(fonted(&fonts, dc).is_err() && default_font(&fonts, dc).is_err() && sans_serif(&fonts, dc).is_none());
        prop_assert_eq!(smooth_of(&fonts, dc), Err(Unsmooth::Unmeasured));
    }

    /// メモリのフォントを測れない理由は、どれも扱わない理由になる。
    #[test]
    fn the_memory_errors_keep_their_reasons(at in 0usize..5) {
        let errors = [MemfontError::NonAscii, MemfontError::Unsized, MemfontError::Overflow, MemfontError::NoOutline, MemfontError::LinkedHeight];
        prop_assert!(matches!(memfont_halt(errors[at]), sake_winapi::step::Halt::Refused(_)));
    }

    /// SYSTEM_FONT は ASCII を測った表で答え、高さと番号は答えない。
    #[test]
    fn the_stock_font_answers_from_its_table(code in 0x20u32..=0x7E) {
        let font = Fonted::Stock;
        let width = metrics::charcode_width(code).unwrap().cast_signed();
        let values = font.char_values(code, Reading::Units, (Shape::Whole, Smooth::Bilevel), CodePage::Japanese).unwrap();
        prop_assert_eq!(values, [0, width, 0]);
        prop_assert!(font.doubles() && font.height().is_err() && font.own_width(code).is_err());
        prop_assert!(font.glyph_values(0, (Shape::Whole, Smooth::Bilevel)).is_err());
    }
}

/// MS ゴシックの半角の字の送り幅は高さの半分で、三つの幅の和は送り幅。
#[test]
fn a_machine_face_splits_its_advance() {
    let files = msgothic();
    let face = find(&files, b"MS Gothic", Asked { charset: 0, pitch_and_family: 0, weight: 0, italic: false }, CodePage::Japanese).unwrap();
    let font = machine(&files, face, &logical(-16)).unwrap();
    assert_eq!(font.height().unwrap(), 16);
    for unit in u32::from(b'!')..=u32::from(b'~') {
        assert_eq!(font.own_width(unit).unwrap(), 8);
        let [before, width, after] = font.char_values(unit, Reading::Units, (Shape::Sides, Smooth::Bilevel), CodePage::Japanese).unwrap();
        assert_eq!(before + width + after, 8, "{unit:#x}");
    }
}
