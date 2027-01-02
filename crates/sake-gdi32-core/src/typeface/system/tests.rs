//! システムのフォント (msgothic.ttc) の面の選び方と字の描き分け。

use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::CodePage;

use crate::typeface::tests::logical;
use super::fitted::byte_code;
use super::{Asked, Choice, Stepping, SystemFace, double_byte, doubles, draws_own_glyph, draws_strike, find, sized, text_face};

/// 機械のフォント msgothic.ttc の面。
pub fn msgothic() -> Vec<FontFile> {
    let fonts = sake_testkit::machine_fonts().unwrap();
    let (name, bytes) = fonts.iter().find(|font| font.0 == "msgothic.ttc").unwrap();
    vec![FontFile { machine: Some((*name).to_owned()), ..FontFile::parse(bytes).unwrap() }]
}

/// 文字集合 `charset` と、幅も家族も決めない lfPitchAndFamily の頼み。
const fn asked(charset: u8) -> Asked {
    Asked { charset, pitch_and_family: 0, weight: 0, italic: false }
}

#[test]
fn faces_are_found_by_every_spelling_of_their_name() {
    let files = msgothic();
    let pgothic = Some(SystemFace { file: 0, face: 2, code_page: CodePage::Western, choice: Choice::Named });
    assert_eq!(find(&files, b"MS PGothic", asked(0), CodePage::Western), pgothic);
    assert_eq!(find(&files, b"ms pgothic\0junk", asked(0), CodePage::Western), pgothic);
    // ＭＳ Ｐゴシック の CP932 のバイト。
    let japanese = [0x82, 0x6c, 0x82, 0x72, 0x20, 0x82, 0x6f, 0x83, 0x53, 0x83, 0x56, 0x83, 0x62, 0x83, 0x4e];
    assert_eq!(find(&files, &japanese, asked(0), CodePage::Japanese), Some(SystemFace { file: 0, face: 2, code_page: CodePage::Japanese, choice: Choice::Named }));
    assert_eq!(find(&files, b"MS UI Gothic", asked(0), CodePage::Western), Some(SystemFace { file: 0, face: 1, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&files, b"MS Gothic", asked(0), CodePage::Western), Some(SystemFace { file: 0, face: 0, code_page: CodePage::Western, choice: Choice::Named }));
    assert_eq!(find(&files, b"", asked(0), CodePage::Western), None);
    assert_eq!(find(&files, b"MS PGothi", asked(0), CodePage::Western), None);
    let chosen = |face, choice| Some(SystemFace { file: 0, face, code_page: CodePage::Japanese, choice });
    assert_eq!(find(&files, b"ms shell dlg", asked(0), CodePage::Japanese), chosen(1, Choice::Substituted));
    assert_eq!(find(&files, b"MS Shell Dlg 2", asked(0x80), CodePage::Japanese), chosen(1, Choice::Shell));
    assert_eq!(find(&files, b"SakeMissing", asked(1), CodePage::Japanese), chosen(2, Choice::Mapped));
    assert_eq!(find(&files, b"SakeMissing", asked(0), CodePage::Japanese), None);
    assert_eq!(find(&files, b"MS Shell Dlg", asked(0x80), CodePage::Western), None);
}

#[test]
fn the_linked_middle_dot_is_refused() {
    let files = msgothic();
    let own = |face: usize, code, code_page| draws_own_glyph(&files[0].faces[face], code, code_page);
    // 等幅の MS Gothic (面 0) はどちらでも、幅の変わる MS PGothic (面 2) は 932 でだけ別のフォントの字になる。隣の字と全角の中点は自分のグリフ。
    assert!(!own(0, 0xFF65, CodePage::Japanese) && !own(0, 0xFF65, CodePage::Western));
    assert!(!own(2, 0xFF65, CodePage::Japanese) && own(2, 0xFF65, CodePage::Western));
    for code in [0xFF64, 0xFF66, 0x30FB] {
        assert!(own(0, code, CodePage::Japanese) && own(2, code, CodePage::Japanese) && own(0, code, CodePage::Western));
    }
}

#[test]
fn the_full_width_letters_depend_on_the_code_page() {
    let doubles = |code, code_page| doubles(code, double_byte(code), code_page);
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
    let files = msgothic();
    for face in &files[0].faces {
        for code in (0..0x1_0100).step_by(7).chain([0x20, 0x41, 0x3042, 0x6F22, 0xFFEE, u32::MAX]) {
            let scanned = face.cmap.iter().find(|(have, _)| *have == code).map(|(_, glyph)| *glyph);
            assert_eq!(face.glyph_of(code), scanned, "{code:#x}");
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// 名前で選んだ面の名前は読めて、命令で決まる大きさでなければ送り幅は hmtx から決めた値。
    #[test]
    fn a_named_face_answers_its_name_and_steps(height in -40i32..-8, outline in 1i32..40, spaced in 1i32..40, byte in 0x20u8..0x7F) {
        let files = msgothic();
        let face = find(&files, b"MS PGothic", asked(0), CodePage::Western);
        prop_assert!(face.is_some());
        if let Some(face) = face {
            let logical = logical(height);
            prop_assert!(text_face(&files, face, &logical).is_ok_and(|name| !name.is_empty()));
            let found = sized(&files, face, &logical);
            if let Ok(found) = found {
                let advance = found.outlined(0, Stepping { outline, spaced });
                let either = advance.is_ok_and(|advance| advance == spaced || advance == outline || advance == outline.saturating_add(1));
                prop_assert!(either);
            }
            prop_assert!(byte_code(&files, face, &logical, byte).is_ok());
        }
    }
}

proptest! {
    /// 行間は、残る em の単位を大きさに比べた値に最も近い画素の数。
    #[test]
    fn the_external_leading_is_the_rounded_rest_of_the_line_gap(gap in 0i16..4000, over in -500i16..500, tall in 1u32..200) {
        let mut files = msgothic();
        let face = &mut files[0].faces[0];
        face.outline.mac = [1800, -400, gap];
        face.win_line = u32::try_from(i32::from(over).saturating_add(2200)).unwrap();
        let found = super::answers::external_leading(face, sake_font::bytecode::Ppem { wide: tall, tall }).unwrap();
        let exact = f64::from(i32::from(gap).saturating_sub(i32::from(over)).max(0)) * f64::from(tall) / f64::from(face.upm);
        prop_assert!((f64::from(found) - exact).abs() <= 0.5);
    }
}
