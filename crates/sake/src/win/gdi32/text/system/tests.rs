//! システムのフォント (msgothic.ttc) の面の選び方と寸法。

use super::{Asked, Choice, FontFile, SystemFace, draws_strike, find, load};
use crate::run::{CodePage, MachineFont};
use crate::win::gdi32::Gdi;

/// 機械のフォント msgothic.ttc の面。
pub(in crate::win::gdi32::text) fn msgothic() -> Vec<FontFile> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let machine: Vec<MachineFont<'_>> = fonts.iter().filter(|(name, _)| *name == "msgothic.ttc").map(|(name, bytes)| MachineFont { name, bytes }).collect();
    load(&machine).unwrap()
}

/// msgothic.ttc を機械のフォントにした Gdi。
fn gdi() -> Gdi {
    Gdi { system: msgothic(), ..Gdi::default() }
}

/// 文字集合 `charset` と、幅も家族も決めない lfPitchAndFamily の頼み。
const fn asked(charset: u8) -> Asked {
    Asked { charset, pitch_and_family: 0 }
}

#[test]
fn faces_are_found_by_every_spelling_of_their_name() {
    let gdi = gdi();
    let pgothic = Some(SystemFace { file: 0, face: 2, code_page: CodePage::Western, choice: Choice::Named });
    assert_eq!(find(&gdi.system, b"MS PGothic", asked(0), CodePage::Western), pgothic);
    assert_eq!(find(&gdi.system, b"ms pgothic\0junk", asked(0), CodePage::Western), pgothic);
    // ＭＳ Ｐゴシック の CP932 のバイト。
    let japanese = [0x82, 0x6c, 0x82, 0x72, 0x20, 0x82, 0x6f, 0x83, 0x53, 0x83, 0x56, 0x83, 0x62, 0x83, 0x4e];
    assert_eq!(find(&gdi.system, &japanese, asked(0), CodePage::Japanese), Some(SystemFace { file: 0, face: 2, code_page: CodePage::Japanese, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"MS UI Gothic", asked(0), CodePage::Western), Some(SystemFace { file: 0, face: 1, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"MS Gothic", asked(0), CodePage::Western), Some(SystemFace { file: 0, face: 0, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&gdi.system, b"", asked(0), CodePage::Western), None);
    assert_eq!(find(&gdi.system, b"MS PGothi", asked(0), CodePage::Western), None);
    let chosen = |face, choice| Some(SystemFace { file: 0, face, code_page: CodePage::Japanese, choice });
    assert_eq!(find(&gdi.system, b"ms shell dlg", asked(0), CodePage::Japanese), chosen(1, Choice::Substituted));
    assert_eq!(find(&gdi.system, b"MS Shell Dlg 2", asked(0x80), CodePage::Japanese), chosen(1, Choice::Substituted));
    assert_eq!(find(&gdi.system, b"SakeMissing", asked(1), CodePage::Japanese), chosen(2, Choice::Mapped));
    assert_eq!(find(&gdi.system, b"SakeMissing", asked(0), CodePage::Japanese), None);
    assert_eq!(find(&gdi.system, b"MS Shell Dlg", asked(0x80), CodePage::Western), None);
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
fn the_linked_middle_dot_is_refused() {
    let gdi = gdi();
    let own = |face: usize, code, code_page| super::draws_own_glyph(&gdi.system[0].faces[face], code, code_page);
    // 等幅の MS Gothic (面 0) はどちらでも、幅の変わる MS PGothic (面 2) は 932 でだけ別のフォントの字になる。隣の字と全角の中点は自分のグリフ。
    assert!(!own(0, 0xFF65, CodePage::Japanese) && !own(0, 0xFF65, CodePage::Western));
    assert!(!own(2, 0xFF65, CodePage::Japanese) && own(2, 0xFF65, CodePage::Western));
    for code in [0xFF64, 0xFF66, 0x30FB] {
        assert!(own(0, code, CodePage::Japanese) && own(2, code, CodePage::Japanese) && own(0, code, CodePage::Western));
    }
}

#[test]
fn the_full_width_letters_depend_on_the_code_page() {
    let doubles = |code, code_page| super::doubles(code, super::double_byte(code), code_page);
    // 位・節の記号・ギリシャ文字・キリル文字・ローマ数字・罫線・全角の空白は、日本語版だけで半角の 2 倍 (guest/glyphadvance.golden)。
    for code in [0xA7, 0x3B1, 0x451, 0x2160, 0x2312, 0x2500, 0x254B, 0x3000] {
        assert_eq!(doubles(code, CodePage::Japanese), Some(true), "{code:x}");
        assert_eq!(doubles(code, CodePage::Western), Some(false), "{code:x}");
    }
    for code in [0x2010, 0x212B, 0x2460, 0x2473, 0x25A0, 0x266F, 0x3001, 0x3042, 0x4E00, 0xFFE5] {
        assert_eq!(doubles(code, CodePage::Japanese), Some(true), "{code:x}");
        assert_eq!(doubles(code, CodePage::Western), Some(true), "{code:x}");
    }
    // CP932 に無い字と UTF-16 の一つの単位に収まらない字は測っていない。1 バイトの字は 2 倍にならない。
    for code in [0xAC00, 0x1_F600] {
        assert_eq!(doubles(code, CodePage::Japanese), None);
        assert_eq!(doubles(code, CodePage::Western), None);
    }
    assert_eq!(doubles(0x41, CodePage::Japanese), Some(false));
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

/// なめらかにする品質 (4) だけが gasp に従い、測っていない品質 (7 から) は描かない (guest/textstrike.golden の quality)。
#[test]
fn the_antialiased_quality_follows_the_gasp_table() {
    for gray in [None, Some(false), Some(true)] {
        let drawn: Vec<u8> = (0..=u8::MAX).filter(|&quality| draws_strike(quality, gray)).collect();
        let expected: &[u8] = if gray == Some(false) { &[0, 1, 2, 3, 4, 5, 6] } else { &[0, 1, 2, 3, 5, 6] };
        assert_eq!(drawn, expected, "{gray:?}");
    }
}
