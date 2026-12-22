//! システムのフォント (msgothic.ttc) の面の選び方と寸法。

use super::{FontFile, SystemFace, find, load};
use crate::run::{CodePage, MachineFont};
use crate::win::gdi32::Gdi;

/// 機械のフォント msgothic.ttc の面。
pub(in crate::win::gdi32::text) fn msgothic() -> Vec<FontFile> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let machine: Vec<MachineFont<'_>> = fonts.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    load(&machine).unwrap()
}

/// msgothic.ttc を機械のフォントにした Gdi。
fn gdi() -> Gdi {
    Gdi { system: msgothic(), ..Gdi::default() }
}

#[test]
fn faces_are_found_by_every_spelling_of_their_name() {
    let gdi = gdi();
    let pgothic = Some(SystemFace { file: 0, face: 2 });
    assert_eq!(find(&gdi.system, b"MS PGothic", CodePage::Western), pgothic);
    assert_eq!(find(&gdi.system, b"ms pgothic\0junk", CodePage::Western), pgothic);
    // ＭＳ Ｐゴシック の CP932 のバイト。
    let japanese = [0x82, 0x6c, 0x82, 0x72, 0x20, 0x82, 0x6f, 0x83, 0x53, 0x83, 0x56, 0x83, 0x62, 0x83, 0x4e];
    assert_eq!(find(&gdi.system, &japanese, CodePage::Japanese), pgothic);
    assert_eq!(find(&gdi.system, b"MS UI Gothic", CodePage::Western), Some(SystemFace { file: 0, face: 1 }));
    assert_eq!(find(&gdi.system, b"MS Gothic", CodePage::Western), Some(SystemFace { file: 0, face: 0 }));
    assert_eq!(find(&gdi.system, b"", CodePage::Western), None);
    assert_eq!(find(&gdi.system, b"MS PGothi", CodePage::Western), None);
}

#[test]
fn the_pgothic_dialog_font_has_measured_base_units() {
    let mut gdi = gdi();
    let font = gdi.dialog_font(-12, 400, b"MS PGothic", CodePage::Western).unwrap();
    // 52 の英字の送り幅 (hmtx を 12 画素にした値) の和 338 と em の画素の数 12 (Windows 実機 guest/sysfont.golden の pn12.letters)。
    assert_eq!(gdi.base_units(font), Ok((7, 12)));
    let missing = gdi.dialog_font(-12, 400, b"No Such Face", CodePage::Western).unwrap();
    assert_eq!(gdi.base_units(missing), Err(crate::win::gdi32::text::font::BaseUnitsError::Unbound));
}

#[test]
fn the_binary_search_finds_what_a_scan_finds() {
    let gdi = gdi();
    for face in &gdi.system[0].faces {
        for code in (0..0x1_0100).step_by(7).chain([0x20, 0x41, 0x3042, 0x6F22, 0xFFEE, u32::MAX]) {
            let scanned = face.cmap.iter().find(|(have, _)| *have == code).map(|(_, glyph)| *glyph);
            assert_eq!(super::glyph_of(face, code), scanned, "{code:#x}");
        }
    }
}
