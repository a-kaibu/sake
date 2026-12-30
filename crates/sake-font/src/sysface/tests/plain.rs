//! 字の命令を使わない大きさの性質。

use super::*;

/// CI の Windows の測定で、自然な測り方の丸めが切り替わる大きさ。
#[test]
fn the_fonts_of_windows_turn_their_programs_off_below_9_pixels() {
    let off = |name: &str, ppem: u16| {
        let file = FontFile::parse(&sake_testkit::machine_font(name).unwrap()).unwrap();
        file.inhibits_instructions(&file.faces[0], ppem).unwrap()
    };
    for name in ["segoeui.ttf", "micross.ttf", "meiryo.ttc"] {
        assert_eq!([off(name, 8), off(name, 9)], [true, false], "{name}");
    }
    assert_eq!([off("msgothic.ttc", 8), off("msgothic.ttc", 255), off("msgothic.ttc", 256)], [false, false, true]);
}

#[test]
fn glyphs_without_instructions_are_plain() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    assert_eq!(file.is_plain_glyph(face, glyph(&file, 0, ' ')), Some(true));
    assert_eq!(file.is_plain_glyph(face, glyph(&file, 0, 'o')), Some(false));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Segoe UI のどのグリフも調べられ、命令の無いグリフは命令を実行しても送り幅が比例の値を丸めたまま。
    #[test]
    fn a_plain_glyph_keeps_the_rounded_advance(glyph in 0u16..600, ppem in 9u16..=40) {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        prop_assert_eq!(file.inhibits_instructions(face, ppem), Some(false));
        if file.is_plain_glyph(face, glyph) == Some(true) {
            let mut machine = file.machine(face, Ppem { wide: u32::from(ppem), tall: u32::from(ppem) }, Set::Whole, Raster::Bilevel).unwrap();
            file.fitted_glyph(face, &mut machine, glyph, 0).unwrap();
            let units = u64::from(face.advances[usize::from(glyph)]);
            let twice = units.strict_mul(u64::from(ppem)).strict_mul(2).strict_add(u64::from(face.upm));
            let pixels = twice.strict_div(u64::from(face.upm).strict_mul(2));
            prop_assert!(i64::from(machine.advance().unwrap()).abs_diff(i64::try_from(pixels).unwrap()) <= 1);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// ClearType の実行の送り幅は白黒の描画の送り幅で、輪郭は送り幅の始まりから送り幅の近くまでに収まる。
    #[test]
    fn a_cleartype_glyph_keeps_the_instructed_advance(code in 0x21u32..=0x7E, ppem in prop_oneof![Just(11u32), Just(13), Just(16), Just(19)]) {
        let file = FontFile::parse(&sake_testkit::machine_font("micross.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let (_, glyph) = *face.cmap.iter().find(|(known, _)| *known == code).unwrap();
        let size = Ppem { wide: ppem, tall: ppem };
        let hinted = file.cleartype_hinted(face, glyph, size, super::super::hinted::Stroke::Plain).unwrap();
        prop_assert_eq!(Some(hinted.advance), file.instructed_advance(face, glyph, size).map(i32::from));
        let limit = i64::from(hinted.advance).saturating_add(2).saturating_mul(64);
        prop_assert!(hinted.contours.iter().flatten().all(|point| point.x >= -128 && point.x <= limit), "{:?}", hinted.contours);
    }
}
