//! システムのフォント (msgothic.ttc) のダイアログの基準の単位。

use sake_font::sysface::FontFile;
use sake::run::{CodePage, MachineFont};
use crate::Gdi;
use sake::win::gui::machine_fonts;

/// 機械のフォント msgothic.ttc の面。
pub(in crate::text) fn msgothic() -> Vec<FontFile> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (name, bytes) = fonts.iter().find(|font| font.0 == "msgothic.ttc").unwrap();
    machine_fonts(&[MachineFont { name, bytes }]).unwrap()
}

/// msgothic.ttc を機械のフォントにした Gdi。
fn gdi() -> Gdi {
    Gdi { system: msgothic(), ..Gdi::default() }
}

#[test]
fn the_pgothic_dialog_font_has_measured_base_units() {
    let mut gdi = gdi();
    let font = gdi.dialog_font(-12, Some(400), b"MS PGothic", CodePage::Western).unwrap();
    // 52 の英字の送り幅 (hmtx を 12 画素にした値) の和 338 と em の画素の数 12 (Windows 実機 guest/sysfont.golden の pn12.letters)。
    assert_eq!(gdi.base_units(font), Ok((7, 12)));
    let missing = gdi.dialog_font(-12, Some(400), b"No Such Face", CodePage::Western).unwrap();
    assert_eq!(gdi.base_units(missing), Err(crate::text::font::BaseUnitsError::Unbound));
}
