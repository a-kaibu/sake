use proptest::prelude::*;

use super::*;
use crate::fonts::WESTERN;

/// 機械の集まりの面 `file`・`face` を選んだ DC。
fn selected(file: &str, face: usize, bold: Option<bool>, italic: bool) -> Selected<'_> {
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

    #[test]
    fn a_simulation_is_added_only_without_a_real_face(bold in any::<Option<bool>>(), italic: bool) {
        let gothic = realized(&WESTERN, selected("MSGOTHIC.TTC", 0, bold, italic));
        let verdana = realized(&WESTERN, selected("verdana.ttf", 0, bold, italic));
        match bold {
            None => {
                prop_assert_eq!(gothic, Err(DwriteCase::GdiWeight));
                prop_assert_eq!(verdana, Err(DwriteCase::GdiWeight));
            }
            Some(bold) => {
                let added = if bold { BOLD } else { 0 } | if italic { OBLIQUE } else { 0 };
                prop_assert_eq!(gothic.map(|look| look.map(|look| look.added)), Ok(Ok(added)));
                if bold || italic {
                    prop_assert_eq!(verdana, Err(DwriteCase::AbsentFontFile));
                } else {
                    prop_assert_eq!(verdana.map(|look| look.map(|look| look.added)), Ok(Ok(0)));
                }
            }
        }
    }
}
