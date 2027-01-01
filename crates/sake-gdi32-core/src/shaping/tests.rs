use proptest::prelude::*;

use sake_kernel32_core::codepage::CodePage;

use super::{count, drawn_kerns, font, glyph, height, kerns, machine_kerns, sides, width};
use crate::fonted::{Fonted, machine};
use crate::lettering::tests::Bare;
use crate::logfont::Bound;
use crate::smooth::Smooth;
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{Choice, SystemFace};
use crate::typeface::tests::logical;

proptest! {
    /// DC でないハンドルにフォントは無く、結んだフォントの無い論理フォントと手放したメモリのフォントは、どの関数も断る。
    #[test]
    fn only_a_bound_font_is_shaped(live: u32, dc: u32, id: u32, unit: u16, tall in -40i32..40) {
        let fonts = Bare(live);
        prop_assert!(font(&fonts, dc).is_none());
        for bound in [Bound::Nothing, Bound::Raster, Bound::Memory(id)] {
            let mut logical = logical(tall);
            logical.bound = bound;
            prop_assert!(glyph(&fonts, &logical, unit).is_err());
            prop_assert!(sides(&fonts, &logical, unit, Smooth::Clear).is_err());
            prop_assert!(kerns(&fonts, &logical, &[unit]).is_err());
            prop_assert!(count(&fonts, &logical).is_err());
            prop_assert!(width(&fonts, &logical, unit).is_err());
            prop_assert!(height(&fonts, &logical).is_err());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    /// 生きたフォントの無い DC の字は詰めない。
    #[test]
    fn a_dc_without_a_font_is_not_kerned(live: u32, dc: u32, letters in proptest::collection::vec(any::<u16>(), 0..12)) {
        prop_assert_eq!(drawn_kerns(&Bare(live), dc, &letters).ok(), Some(vec![0; letters.len()]));
    }

    /// 機械の書体の詰め幅は、グリフと同じ数だけあるか、測っていない。空の並びは空。
    #[test]
    fn a_machine_face_kerns_each_glyph(tall in 9i32..40, glyphs in proptest::collection::vec(1u16..200, 1..12), face in 0usize..3) {
        let files = msgothic();
        let chosen = SystemFace { file: 0, face, code_page: CodePage::Western, choice: Choice::Named };
        let logical = logical(tall);
        let Ok(Fonted::Machine(found, _)) = machine(&files, chosen, &logical) else { return Err(TestCaseError::fail("機械の書体")) };
        let kerns = machine_kerns(&found, &glyphs);
        prop_assert!(kerns.is_none_or(|kerns| kerns.len() == glyphs.len()));
        prop_assert_eq!(machine_kerns(&found, &[]), Some(Vec::new()));
    }
}
