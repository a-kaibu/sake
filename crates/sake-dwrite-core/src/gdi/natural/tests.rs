use super::{Cell, MeasuredFace, Natural, Proportion, unhinted, unhinted_natural};
use proptest::prelude::*;
use sake_font::sysface::FontFile;

fn segoe() -> FontFile {
    FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap()
}

#[test]
fn only_the_measured_families_are_named() {
    let named = |name: &str| MeasuredFace::named(&name.encode_utf16().collect::<Vec<u16>>());
    assert_eq!([named("Segoe UI"), named("Microsoft Sans Serif"), named("MS UI Gothic"), named("Meiryo UI"), named("MS Gothic"), named("Verdana")], [Some(MeasuredFace::SegoeUi), Some(MeasuredFace::SansSerif), Some(MeasuredFace::Gothic), Some(MeasuredFace::Meiryo), None, Some(MeasuredFace::Verdana)]);
}

/// 値は Windows 実機 (日本語版の GetGdiCompatibleGlyphMetrics) の Meiryo。
#[test]
fn measured_natural_widths_of_meiryo_are_those_of_windows() {
    let file = FontFile::parse(&sake_testkit::machine_font("meiryo.ttc").unwrap()).unwrap();
    let width = |units, ppem: u16| match MeasuredFace::Meiryo.natural(&file, &file.faces[0], Cell { glyph: 0, ppem }, None)? {
        Natural::Proportional { instructions_off } => unhinted_natural(Proportion { units, upm: 2048 }, ppem, instructions_off),
        Natural::Instructed(_) => None,
    };
    assert_eq!([width(1533, 6), width(1398, 8), width(1701, 9), width(715, 10), width(1020, 11)], [Some(4), Some(5), Some(8), Some(4), Some(6)]);
    assert_eq!([width(1000, 5), width(1000, 65)], [None, None]);
}

/// 1/12 画素を経る丸めと、prep が命令を止める大きさの丸めは、ちょうど境の下で分かれる。値は Windows 実機の Segoe UI の幅と同じ式。
#[test]
fn unhinted_widths_round_through_twelfths() {
    // 15 / 32 画素は 1/12 画素で 6 / 12 になり 1 に上がる。
    let width = Proportion { units: 120, upm: 2048 };
    assert_eq!([unhinted_natural(width, 8, false), unhinted_natural(width, 8, true)], [Some(1), Some(0)]);
    assert_eq!(unhinted_natural(Proportion { units: 1, upm: 0 }, 8, false), None);
    let measured = |units, ppem, off| unhinted_natural(Proportion { units, upm: 2048 }, ppem, off);
    assert_eq!([measured(1407, 8, true), measured(1401, 8, true), measured(1147, 8, true)], [Some(6), Some(5), Some(4)]);
    assert_eq!([measured(1188, 9, false), measured(1200, 11, false), measured(1000, 1, false)], [Some(5), Some(6), Some(1)]);
}

#[test]
fn glyphs_without_instructions_need_no_measured_table() {
    let file = segoe();
    let face = &file.faces[0];
    let glyph = |ch: char| face.cmap.iter().find(|(point, _)| *point == u32::from(ch)).map(|(_, glyph)| *glyph).unwrap();
    let at = |ch, ppem| unhinted(&file, face, Cell { glyph: glyph(ch), ppem });
    assert_eq!([at(' ', 8), at(' ', 9), at('o', 8)], [Some(true), Some(false), None]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// 命令の無いグリフの自然な幅は、比例の幅と 1 画素より離れない。
    #[test]
    fn an_unhinted_width_stays_beside_the_proportional_one(units in 0u16..=4096, upm in 64u16..=16384, ppem in 1u16..=1000, off: bool) {
        let width = unhinted_natural(Proportion { units, upm }, ppem, off).unwrap();
        let exact = f64::from(units) * f64::from(ppem) / f64::from(upm);
        prop_assert!((f64::from(width) - exact).abs() < 1.0);
    }

    /// どのグリフと大きさでも、答えるのは命令の無いグリフの、ビットマップの無い大きさだけ。
    #[test]
    fn only_unhinted_glyphs_are_answered(glyph in 0u16..300, ppem in 1u16..=96) {
        let file = segoe();
        let face = &file.faces[0];
        let answered = unhinted(&file, face, Cell { glyph, ppem });
        prop_assert!(answered.is_none() || file.is_plain_glyph(face, glyph) == Some(true) && !face.has_strike(u32::from(ppem)));
    }

    /// 測った大きさの内は答え、外は断る。命令の決める幅は比例の幅から 2 画素より離れない。
    #[test]
    fn a_measured_face_answers_inside_its_sizes(glyph in 0u16..300, ppem in 1u16..=160) {
        let file = segoe();
        let face = &file.faces[0];
        let answered = MeasuredFace::SegoeUi.natural(&file, face, Cell { glyph, ppem }, None);
        prop_assert_eq!(answered.is_some(), ppem <= 128);
        if let Some(Natural::Instructed(pixels)) = answered {
            let exact = f64::from(face.advances[usize::from(glyph)]) * f64::from(ppem) / f64::from(face.upm);
            prop_assert!((f64::from(pixels) - exact).abs() < 2.0);
        }
    }

    #[test]
    fn a_name_that_is_longer_than_a_measured_family_is_not_it(tail in proptest::collection::vec(1_u16..128, 1..8)) {
        let name: Vec<u16> = "Segoe UI".encode_utf16().chain(tail).collect();
        prop_assert_eq!(MeasuredFace::named(&name), None);
    }
}
