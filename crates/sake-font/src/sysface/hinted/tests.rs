use crate::bytecode::{Ppem, Raster, Set};
use crate::sysface::FontFile;
use super::Run;
use proptest::prelude::*;

/// Segoe UI の全グリフの、hdmx に記録のある大きさでは、命令を実行した送り幅が記録と同じであること (記録は字の命令で作った値)。
#[test]
fn the_instructed_advances_agree_with_the_device_table() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    for ppem in [11_u16, 16, 24, 50] {
        let size = Ppem { wide: u32::from(ppem), tall: u32::from(ppem) };
        let mut machine = file.machine(face, size, Set::Whole, Raster::Bilevel).unwrap();
        for glyph in 0..600 {
            let recorded = file.device_advance(face, glyph, u32::from(ppem)).unwrap();
            // 比例する大きさのグリフは、記録も命令の値でなく比例の値を持つことがある。
            if file.linear_from(face, glyph).is_some_and(|from| u16::from(from) <= ppem) {
                continue;
            }
            file.fitted_glyph(face, &mut machine, glyph, 0).unwrap();
            assert_eq!(machine.advance(), Some(i32::from(recorded)), "{ppem} 画素のグリフ {glyph}");
            assert_eq!(file.instructed_advance(face, glyph, size), Some(u16::from(recorded)));
        }
    }
}

/// CI の Windows の IDWriteFontFace::GetGdiCompatibleGlyphMetrics (useGdiNatural) が、字の命令を実行しない式の幅と違う値や、白黒の
/// 実行と違う値を答えるグリフ。自然な測り方の実行の送り幅を 1/12 画素を経て丸めると同じになる。
#[test]
fn the_natural_advances_are_those_of_windows() {
    // (書体, (グリフ, ppem, Windows の幅の画素の数))。983 と 1535 は複合のグリフ、26 は送り幅の始まりを SHPIX で動かす字。
    let measured: [(&str, &[(u16, u32, u32)]); 2] = [("segoeui.ttf", &[(82, 11, 7), (983, 12, 12)]), ("micross.ttf", &[(76, 28, 7), (26, 12, 7), (26, 14, 8), (1535, 9, 5)])];
    for (name, glyphs) in measured {
        let file = FontFile::parse(&sake_testkit::machine_font(name).unwrap()).unwrap();
        for &(glyph, ppem, pixels) in glyphs {
            let size = Ppem { wide: ppem, tall: ppem };
            let fine = file.natural_instructed_advance(&file.faces[0], glyph, size).unwrap();
            assert_eq!(((fine * 12 + 32) / 64 + 6) / 12, pixels, "{name} の {ppem} 画素のグリフ {glyph}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 灰色の実行のどのグリフと大きさでも、送り幅は白黒の描画の送り幅であること。
    #[test]
    fn the_gray_outlines_keep_the_bilevel_advance(glyph in 0_u16..600, ppem in 9_u32..=72) {
        let file = FontFile::parse(&sake_testkit::machine_font("verdana.ttf").unwrap()).unwrap();
        let (face, size) = (&file.faces[0], Ppem { wide: ppem, tall: ppem });
        let hinted = file.gray_hinted(face, glyph, size).unwrap();
        prop_assert_eq!(Some(hinted.advance), file.instructed_advance(face, glyph, size).map(i32::from));
    }

    /// Segoe UI のどのグリフと大きさでも命令を実行できて、画素に丸めた送り幅は比例の幅から 2 画素より離れない。
    #[test]
    fn the_natural_advances_stay_near_the_design_advances(glyph in 0_u16..5000, ppem in 1_u32..=128) {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let units = face.advances.get(usize::from(glyph)).or_else(|| face.advances.last()).copied().unwrap();
        let upm = u32::from(face.upm);
        let linear = u32::from(units).saturating_mul(ppem).saturating_mul(2).saturating_add(upm).checked_div(upm.saturating_mul(2)).unwrap();
        let fine = file.natural_instructed_advance(face, glyph, Ppem { wide: ppem, tall: ppem }).unwrap();
        let pixels = (fine.saturating_mul(12).saturating_add(32) / 64).saturating_add(6) / 12;
        prop_assert!(pixels.abs_diff(linear) <= 2);
    }
}

/// CI の Windows の測定: 複合のグリフの命令は、大きさを掛けたままの送り幅の端との距離を見る。
#[test]
fn a_composite_measures_from_the_unrounded_advance() {
    let file = FontFile::parse(&sake_testkit::machine_font("micross.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    let width = |ch: char, ppem: u32| {
        let (_, glyph) = *face.cmap.iter().find(|(code, _)| *code == u32::from(ch)).unwrap();
        file.instructed_advance(face, glyph, Ppem { wide: ppem, tall: ppem }).unwrap()
    };
    assert_eq!([110, 111, 112].map(|ppem| width('i', ppem)), [24, 24, 25]);
    assert_eq!([110, 111, 112].map(|ppem| width('\u{ef}', ppem)), [24, 25, 25]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// 字の幅を測る実行は、白黒と ClearType で輪郭の数と点の数が同じで、点は em の二倍の幅に収まる。
    #[test]
    fn a_measured_outline_has_the_same_shape_in_both_runs(code in 0x21u32..=0x7E, ppem in 8u32..=24) {
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let (_, glyph) = *face.cmap.iter().find(|(known, _)| *known == code).unwrap();
        let size = Ppem { wide: ppem, tall: ppem };
        let plain = file.fitted(face, glyph, size, Run::Bilevel).unwrap();
        let clear = file.fitted(face, glyph, size, Run::ClearType).unwrap();
        prop_assert_eq!(plain.iter().map(Vec::len).collect::<Vec<_>>(), clear.iter().map(Vec::len).collect::<Vec<_>>());
        let em = i64::from(ppem).saturating_mul(64);
        prop_assert!(plain.iter().chain(&clear).flatten().all(|point| point.x >= em.saturating_neg() && point.x <= em.saturating_mul(2)));
    }
}
