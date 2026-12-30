//! 機械のフォント msgothic.ttc の字の形の性質。

use super::Sized;
use proptest::prelude::*;
use sake_font::sysface::FontFile;

fn msgothic() -> FontFile {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (_, bytes) = fonts.iter().find(|font| font.0 == "msgothic.ttc").unwrap();
    FontFile::parse(bytes).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_face_stays_solid_exactly_when_its_gasp_table_refuses_gray(face in any::<prop::sample::Index>(), ppem in 1u32..300) {
        let file = msgothic();
        let face = &file.faces[face.index(file.faces.len())];
        let (solid, grays) = (Sized { file: &file, face, ppem, bold: false, slanted: false }.stays_solid(), face.grays(ppem));
        prop_assert_eq!(solid, grays == Some(false));
    }

    #[test]
    fn a_bare_outline_has_one_row_per_line_and_boldness_only_widens_it(glyph in 0u16..4000, ppem in 6u32..48, slanted: bool) {
        let file = msgothic();
        let plain = Sized { file: &file, face: &file.faces[0], ppem, bold: false, slanted };
        let (rows, struck) = (plain.bare(glyph), Sized { bold: true, ..plain }.bare(glyph));
        let (Some(rows), Some(struck)) = (rows, struck) else {
            return Ok(());
        };
        prop_assert!(rows.windows(2).all(|pair| pair[0].row < pair[1].row || (pair[0].row == pair[1].row && pair[0].right() <= pair[1].left)));
        let widest = |rows: &[super::Row]| rows.iter().map(super::Row::right).max();
        prop_assert!(widest(&struck) >= widest(&rows));
    }
}
