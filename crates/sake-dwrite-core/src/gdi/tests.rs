use super::{Cell, Design, Measured, MeasuredFace, Grid, Hinting, Letter, Proportion, advance, line, unhinted, unhinted_natural};
use proptest::prelude::*;
use sake_font::sysface::FontFile;

fn grid(pixels: f32) -> Grid {
    Grid::new(pixels, 1.0, 1.0).unwrap()
}

/// MS Gothic の字 (`units` は 128 が半角、256 が全角)。
fn gothic(units: u16, strike: bool) -> Letter {
    Letter { units, upm: 256, fixed_average: Some(128), hinting: Hinting::Scaled, strike }
}

#[test]
fn the_grid_rounds_the_size_to_the_nearest_pixel() {
    assert_eq!(Grid::new(11.0, 1.25, 1.0).map(Grid::ppem), Some(14));
    assert_eq!(Grid::new(16.5, 1.0, 1.0).map(Grid::ppem), Some(17));
    assert_eq!(Grid::new(12.0, 1.0, 2.0).map(Grid::ppem), Some(24));
    assert_eq!(Grid::new(12.0, 0.0, 1.0), None);
    assert_eq!(Grid::new(12.0, -1.0, 1.0), None);
    assert_eq!(Grid::new(f32::NAN, 1.0, 1.0), None);
    assert_eq!(Grid::new(100_000.0, 1.0, 1.0), None);
}

#[test]
fn a_pixel_count_comes_back_in_dips() {
    let grid = Grid::new(11.0, 1.25, 1.0).unwrap();
    assert_eq!(grid.dips(14).to_bits(), 11.2_f32.to_bits());
}

#[test]
fn a_fixed_pitch_full_width_is_two_halves() {
    assert_eq!(advance(gothic(256, true), grid(11.0), false), Some(12));
    assert_eq!(advance(gothic(128, true), grid(11.0), false), Some(6));
    assert_eq!(advance(gothic(256, false), grid(10.5), false), Some(11));
    assert_eq!(advance(gothic(256, false), grid(16.75), false), Some(18));
    assert_eq!(advance(gothic(256, false), grid(35.0), false), Some(36));
    assert_eq!(advance(gothic(256, false), grid(35.0), true), Some(35));
    assert_eq!(advance(gothic(256, true), grid(11.0), true), Some(12));
}

#[test]
fn smooth_proportional_letters_are_refused() {
    let letter = Letter { units: 100, upm: 256, fixed_average: None, hinting: Hinting::Scaled, strike: false };
    assert_eq!(advance(letter, grid(30.0), false), Some(12));
    assert_eq!(advance(letter, grid(30.0), true), None);
}

#[test]
fn instructed_letters_take_the_width_of_their_instructions() {
    let letter = |pixels| Letter { units: 100, upm: 256, fixed_average: None, hinting: Hinting::Instructed { classic: pixels, natural: None }, strike: false };
    assert_eq!(advance(letter(Some(13)), grid(30.0), false), Some(13));
    assert_eq!(advance(letter(Some(13)), grid(30.0), true), None);
    assert_eq!(advance(letter(None), grid(30.0), false), None);
}

/// Segoe UI の自然な測り方の幅は Windows 実機 (CI の GetGdiCompatibleGlyphMetrics) の値。
#[test]
fn measured_natural_widths_are_those_of_windows() {
    let width = |units, glyph, ppem: u16, classic| {
        let hinting = Hinting::Instructed { classic: Some(classic), natural: Some(Measured { face: MeasuredFace::SegoeUi, glyph, gridfit: ppem > 8 }) };
        advance(Letter { units, upm: 2048, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), true)
    };
    // 8 ppem 以下は 1/64 画素を経るだけ、9 ppem 以上は 1/12 画素も経る。
    assert_eq!([width(1407, 56, 8, 5), width(1401, 1, 8, 5), width(1147, 1, 8, 4)], [Some(6), Some(5), Some(4)]);
    assert_eq!([width(1188, 1, 9, 5), width(1200, 1, 11, 6)], [Some(5), Some(6)]);
    // 1 ppem は格子への合わせを許さない大きさでも 1/12 画素を経る。
    assert_eq!(width(1000, 1, 1, 9), Some(1));
    // 字の命令の幅になるグリフと大きさ。
    assert_eq!([width(1200, 82, 11, 7), width(1362, 3005, 16, 10), width(1362, 2999, 16, 10)], [Some(7), Some(10), Some(11)]);
    assert_eq!([width(1362, 3005, 65, 43), width(1200, 1, 129, 75)], [Some(43), None]);
    // Microsoft Sans Serif は 28 ppem の決まったグリフで命令の幅、MS PGothic は格子の式で、64 ppem の外は断る。
    let other = |face, units, upm, glyph, ppem: u16| {
        let measured = Measured { face, glyph, gridfit: ppem > 8 };
        let hinting = Hinting::Instructed { classic: Some(99), natural: Some(measured) };
        advance(Letter { units, upm, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), true)
    };
    assert_eq!([other(MeasuredFace::SansSerif, 467, 2048, 76, 28), other(MeasuredFace::SansSerif, 467, 2048, 1, 28)], [Some(99), Some(6)]);
    assert_eq!([other(MeasuredFace::Gothic, 128, 256, 1, 23), other(MeasuredFace::Gothic, 128, 256, 1, 65)], [Some(12), None]);
}

/// 値は Windows 実機 (CI の GetGdiCompatibleGlyphMetrics) の MS PGothic の「ぐ」(18146 番目はグリフ 18146) と半角の 'O'。
#[test]
fn the_kana_of_pgothic_take_the_widths_of_windows() {
    let file = FontFile::parse(&sake_testkit::machine_font("msgothic.ttc").unwrap()).unwrap();
    let face = &file.faces[2];
    let width = |glyph, ppem| {
        let hinting = Hinting::of(&file, face, 2, Cell { glyph, ppem });
        advance(Letter { units: face.advances[usize::from(glyph)], upm: face.upm, fixed_average: None, hinting, strike: face.has_strike(u32::from(ppem)) }, grid(f32::from(ppem)), false)
    };
    // ビットマップの幅、命令の幅、比例の幅 (LTSH の大きさ以上)。
    assert_eq!([width(18144, 7), width(18146, 26), width(16197, 12)], [Some(7), Some(26), Some(4)]);
}

/// 値は Windows 実機 (日本語版の GetGdiCompatibleGlyphMetrics) の Meiryo。
#[test]
fn measured_natural_widths_of_meiryo_are_those_of_windows() {
    let width = |units, ppem: u16| {
        let measured = Measured { face: MeasuredFace::Meiryo, glyph: 0, gridfit: ppem > 10 };
        let hinting = Hinting::Instructed { classic: None, natural: Some(measured) };
        advance(Letter { units, upm: 2048, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), true)
    };
    assert_eq!([width(1533, 6), width(1398, 8), width(1701, 9), width(715, 10), width(1020, 11)], [Some(4), Some(5), Some(8), Some(4), Some(6)]);
    assert_eq!([width(1000, 5), width(1000, 65)], [None, None]);
}

#[test]
fn only_the_measured_families_are_named() {
    let named = |name: &str| MeasuredFace::named(&name.encode_utf16().collect::<Vec<u16>>());
    assert_eq!([named("Segoe UI"), named("Microsoft Sans Serif"), named("MS UI Gothic"), named("Meiryo UI"), named("MS Gothic")], [Some(MeasuredFace::SegoeUi), Some(MeasuredFace::SansSerif), Some(MeasuredFace::Gothic), Some(MeasuredFace::Meiryo), None]);
}

/// 1 対 1 の比の組が一つで、大きさ 11 に 11 と -2 を持つ VDMX の表。
fn table() -> Vec<u8> {
    let words: [u16; 3] = [1, 1, 1];
    let mut table: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
    table.extend([1, 1, 1, 1]);
    table.extend(12_u16.to_be_bytes());
    table.extend([0, 1, 11, 11]);
    table.extend([11_u16, 11, 2_u16.wrapping_neg()].iter().flat_map(|word| word.to_be_bytes()));
    table
}

#[test]
fn the_line_follows_the_vdmx_table() {
    assert_eq!(line(Some(&table()), Design { ascent: 2210, descent: 514, upm: 2048 }, grid(11.0)), Some((11, 2)));
    assert_eq!(line(Some(&table()), Design { ascent: 2210, descent: 514, upm: 2048 }, grid(12.0)), Some((13, 3)));
    assert_eq!(line(None, Design { ascent: 220, descent: 36, upm: 256 }, grid(32.0)), Some((28, 5)));
    assert_eq!(line(Some(&[0, 1]), Design { ascent: 220, descent: 36, upm: 256 }, grid(32.0)), None);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_full_width_letter_is_within_one_pixel_of_its_design_width(pixels in 1.0_f32..2000.0, natural: bool, strike: bool) {
        let grid = grid(pixels);
        let full = advance(gothic(256, strike), grid, natural);
        if let Some(full) = full {
            prop_assert!(i32::from(full).abs_diff(i32::from(grid.ppem())) <= 1);
        } else {
            prop_assert!(false, "MS Gothic の全角は決まる");
        }
    }

    #[test]
    fn a_line_is_never_read_past_the_table(bytes in proptest::collection::vec(any::<u8>(), 0..64), pixels in 1.0_f32..300.0) {
        let _ = std::hint::black_box(line(Some(&bytes), Design { ascent: 220, descent: 36, upm: 256 }, grid(pixels)));
    }

    #[test]
    fn a_measured_natural_width_is_within_one_pixel_of_the_linear_one(units in 0_u16..4096, ppem in 1_u16..=128, gridfit: bool) {
        let hinting = Hinting::Instructed { classic: None, natural: Some(Measured { face: MeasuredFace::SegoeUi, glyph: 0, gridfit }) };
        let width = advance(Letter { units, upm: 2048, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), true).unwrap();
        let linear = f64::from(units) * f64::from(ppem) / 2048.0;
        prop_assert!((f64::from(width) - linear).abs() < 0.6);
    }

    #[test]
    fn a_name_that_is_longer_than_a_measured_family_is_not_it(tail in proptest::collection::vec(1_u16..128, 1..8)) {
        let name: Vec<u16> = "Segoe UI".encode_utf16().chain(tail).collect();
        prop_assert_eq!(MeasuredFace::named(&name), None);
    }

    #[test]
    fn a_pixel_count_is_the_same_count_of_dips_at_one_pixel_per_dip(count: u16) {
        prop_assert_eq!(grid(12.0).dips(count).to_bits(), f32::from(count).to_bits());
    }
}

/// 1/12 画素を経る丸めと、prep が命令を止める大きさの丸めは、ちょうど境の下で分かれる。
#[test]
fn unhinted_widths_round_through_twelfths() {
    // 15 / 32 画素は 1/12 画素で 6 / 12 になり 1 に上がる。
    let width = Proportion { units: 120, upm: 2048 };
    assert_eq!([unhinted_natural(width, 8, false), unhinted_natural(width, 8, true)], [Some(1), Some(0)]);
    assert_eq!(unhinted_natural(Proportion { units: 1, upm: 0 }, 8, false), None);
}

#[test]
fn glyphs_without_instructions_need_no_measured_table() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    let glyph = |ch: char| face.cmap.iter().find(|(point, _)| *point == u32::from(ch)).map(|(_, glyph)| *glyph).unwrap();
    let at = |ch, ppem| unhinted(&file, face, Cell { glyph: glyph(ch), ppem });
    assert_eq!([at(' ', 8), at(' ', 9), at('o', 8)], [Some(true), Some(false), None]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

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
        let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
        let face = &file.faces[0];
        let answered = unhinted(&file, face, Cell { glyph, ppem });
        prop_assert!(answered.is_none() || file.is_plain_glyph(face, glyph) == Some(true) && !face.has_strike(u32::from(ppem)));
    }
}
