//! 太さと斜体で選ぶ面。

use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::CodePage;

use super::*;
use crate::logfont::Choice;

/// 機械の Verdana の四つの面 (普通・太字・斜体・太字の斜体の順)。
fn verdana() -> Vec<FontFile> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    ["verdana.ttf", "verdanab.ttf", "verdanai.ttf", "verdanaz.ttf"]
        .iter()
        .map(|want| FontFile::parse(fonts.iter().find(|font| font.0 == *want).unwrap().1).unwrap())
        .collect()
}

#[test]
fn the_measured_families_are_found_by_name() {
    let of = |name: &str| Family::of(&name.encode_utf16().collect::<Vec<u16>>());
    assert_eq!([of("Segoe UI"), of("Verdana"), of("Yu Gothic"), of("Yu Gothic UI"), of("Meiryo"), of("Times New Roman")], [Family::Latin, Family::Latin, Family::Gothic, Family::Paired, Family::Paired, Family::Times]);
    assert_eq!(of("Segoe UI Light"), Family::Single);
}

proptest! {
    #[test]
    fn the_heavier_the_weight_the_bolder_the_face(weight in 0u32..1000, italic: bool) {
        let cut = |family: Family, weight| family.cut(Style { weight, italic });
        prop_assert_eq!(cut(Family::Single, weight), Some(Cut::Regular));
        for family in [Family::Latin, Family::Gothic] {
            if weight >= 612 {
                prop_assert_eq!(cut(family, weight), Some(Cut::Bold));
            }
            if weight < 550 {
                prop_assert_eq!(cut(family, weight), Some(Cut::Regular));
            }
        }
        for family in [Family::Paired, Family::Times] {
            prop_assert_eq!(cut(family, weight).is_none(), (501..700).contains(&weight));
        }
    }

    #[test]
    fn the_style_picks_among_the_faces_of_one_family(from in 0usize..4, weight in 0u32..1000, slanted: bool) {
        let files = verdana();
        let found = SystemFace { file: from, face: 0, code_page: CodePage::Western, choice: Choice::Named };
        let style = Style { weight, italic: slanted };
        let picked = restyled(&files, found, style);
        let face = &files[picked.file].faces[0];
        prop_assert_eq!(italic(face), slanted);
        prop_assert!(suits(face, style));
        prop_assert_eq!(unpainted(face), slanted || face.weight >= 700);
    }
}
