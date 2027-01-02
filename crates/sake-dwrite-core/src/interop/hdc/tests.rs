use proptest::prelude::*;

use super::*;
use crate::fonts::WESTERN;

/// 機械の集まりの面 `file`・`face` を選んだ DC。
fn selected(file: &str, face: usize, bold: bool, italic: bool) -> Selected<'_> {
    Selected::Face { file, face, bold, italic }
}

#[test]
fn a_dc_without_a_face_fails_as_on_windows() {
    assert_eq!(realized(&WESTERN, Selected::NoDc), Ok(Err(E_FAIL)));
    assert_eq!(realized(&WESTERN, Selected::Raster), Ok(Err(DWRITE_E_FILEFORMAT)));
    assert_eq!(realized(&WESTERN, Selected::Registered), Err(DwriteCase::RegisteredFont));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 合成の太字は GDI の言うとおり、斜体の模倣は直立の面に斜体を頼んだときだけ。
    #[test]
    fn simulations_follow_what_gdi_synthesizes(bold: bool, italic: bool) {
        for (file, slanted) in [("MSGOTHIC.TTC", false), ("verdana.ttf", false), ("verdanaz.ttf", true)] {
            let added = if bold { BOLD } else { 0 } | if italic && !slanted { OBLIQUE } else { 0 };
            let found = realized(&WESTERN, selected(file, 0, bold, italic));
            prop_assert_eq!(found.map(|look| look.map(|look| look.added)), Ok(Ok(added)));
        }
    }
}
