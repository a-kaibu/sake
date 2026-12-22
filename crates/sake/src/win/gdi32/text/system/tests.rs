//! システムのフォント (msgothic.ttc) の面の選び方と寸法。

use super::{Choice, SystemFace, find, load};
use crate::run::{CodePage, MachineFont};
use crate::win::gdi32::Gdi;

/// msgothic.ttc を機械のフォントにした Gdi。
fn gdi() -> Gdi {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let machine: Vec<MachineFont<'_>> = fonts.iter().map(|(name, bytes)| MachineFont { name, bytes }).collect();
    Gdi { system: load(&machine).unwrap(), ..Gdi::default() }
}

#[test]
fn faces_are_found_by_every_spelling_of_their_name() {
    let gdi = gdi();
    let pgothic = Some(SystemFace { file: 0, face: 2, code_page: CodePage::Western, choice: Choice::Named });
    assert_eq!(find(&gdi.system, b"MS PGothic", 0, CodePage::Western), pgothic);
    assert_eq!(find(&gdi.system, b"ms pgothic\0junk", 0, CodePage::Western), pgothic);
    // ＭＳ Ｐゴシック の CP932 のバイト。
    let japanese = [0x82, 0x6c, 0x82, 0x72, 0x20, 0x82, 0x6f, 0x83, 0x53, 0x83, 0x56, 0x83, 0x62, 0x83, 0x4e];
    assert_eq!(find(&gdi.system, &japanese, 0, CodePage::Japanese), Some(SystemFace { file: 0, face: 2, code_page: CodePage::Japanese, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"MS UI Gothic", 0, CodePage::Western), Some(SystemFace { file: 0, face: 1, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"MS Gothic", 0, CodePage::Western), Some(SystemFace { file: 0, face: 0, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"", 0, CodePage::Western), None);
    assert_eq!(find(&gdi.system, b"MS PGothi", 0, CodePage::Western), None);
    let chosen = |face, choice| Some(SystemFace { file: 0, face, code_page: CodePage::Japanese, choice });
    assert_eq!(find(&gdi.system, b"ms shell dlg", 0, CodePage::Japanese), chosen(1, Choice::Substituted));
    assert_eq!(find(&gdi.system, b"MS Shell Dlg 2", 0x80, CodePage::Japanese), chosen(1, Choice::Substituted));
    assert_eq!(find(&gdi.system, b"SakeMissing", 1, CodePage::Japanese), chosen(2, Choice::Mapped));
    assert_eq!(find(&gdi.system, b"SakeMissing", 0, CodePage::Japanese), None);
    assert_eq!(find(&gdi.system, b"MS Shell Dlg", 0x80, CodePage::Western), None);
}

#[test]
fn the_pgothic_dialog_font_has_measured_base_units() {
    let mut gdi = gdi();
    let font = gdi.dialog_font(-12, Some(400), b"MS PGothic", CodePage::Western).unwrap();
    // 52 の英字の送り幅 (hmtx を 12 画素にした値) の和 338 と em の画素の数 12 (Windows 実機 guest/sysfont.golden の pn12.letters)。
    assert_eq!(gdi.base_units(font), Ok((7, 12)));
    let missing = gdi.dialog_font(-12, Some(400), b"No Such Face", CodePage::Western).unwrap();
    assert_eq!(gdi.base_units(missing), Err(crate::win::gdi32::text::font::BaseUnitsError::Unbound));
}
