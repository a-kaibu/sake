use super::{BrokenTable, Cell, Design, Faced, Grid, Hinting, Letter, Natural, Sent, advance, letter_pixels, line, listed_line};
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

/// 値は Windows 実機 (CI の GetGdiCompatibleGlyphMetrics) の MS PGothic の「ぐ」(18146 番目はグリフ 18146) と半角の 'O'。
#[test]
fn the_kana_of_pgothic_take_the_widths_of_windows() {
    let file = FontFile::parse(&sake_testkit::machine_font("msgothic.ttc").unwrap()).unwrap();
    let face = &file.faces[2];
    let width = |glyph, ppem| {
        let hinting = Hinting::of(&file, face, 2, Cell { glyph, ppem }, false);
        advance(Letter { units: face.advances[usize::from(glyph)], upm: face.upm, fixed_average: None, hinting, strike: face.has_strike(u32::from(ppem)) }, grid(f32::from(ppem)), false)
    };
    // ビットマップの幅、命令の幅、比例の幅 (LTSH の大きさ以上)。
    assert_eq!([width(18144, 7), width(18146, 26), width(16197, 12)], [Some(7), Some(26), Some(4)]);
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
    assert_eq!(listed_line(Some(&[0, 1]), 32.0), Err(BrokenTable));
    assert_eq!(listed_line(Some(&table()), 11.4), Ok(Some((11, 2))));
    assert_eq!(listed_line(Some(&table()), 12.0), Ok(None));
}

#[test]
fn a_stretched_line_is_hinted_twice_stretched_and_brought_back() {
    let design = Design { ascent: 2210, descent: 514, upm: 2048 };
    let stretched = Grid::new(8.0, 1.0, 1.5).unwrap();
    assert_eq!(line(None, design, stretched), Some((13, 3)));
    assert_eq!(line(Some(&table()), design, Grid::new(11.0, 1.0, 1.0).unwrap()), Some((11, 2)));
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
    fn only_a_size_from_one_pixel_is_looked_up_in_the_table(pixels in -10.0_f32..0.4) {
        prop_assert_eq!(listed_line(Some(&table()), pixels), Ok(None));
        prop_assert_eq!(listed_line(None, -pixels), Ok(None));
    }

    #[test]
    fn a_line_is_never_read_past_the_table(bytes in proptest::collection::vec(any::<u8>(), 0..64), pixels in 1.0_f32..300.0) {
        let _ = std::hint::black_box(line(Some(&bytes), Design { ascent: 220, descent: 36, upm: 256 }, grid(pixels)));
    }

    #[test]
    fn a_pixel_count_is_the_same_count_of_dips_at_one_pixel_per_dip(count: u16) {
        prop_assert_eq!(grid(12.0).dips(count).to_bits(), f32::from(count).to_bits());
    }
}

/// 値は Windows 実機 (CI の GetGdiCompatibleGlyphMetrics、useGdiNatural) の幅。
#[test]
fn the_natural_widths_of_the_machine_fonts_are_those_of_windows() {
    let load = |name| FontFile::parse(&sake_testkit::machine_font(name).unwrap()).unwrap();
    let width = |file: &FontFile, glyph: u16, ppem: u16| {
        let face = &file.faces[0];
        let hinting = Hinting::of(file, face, 0, Cell { glyph, ppem }, true);
        advance(Letter { units: face.advances[usize::from(glyph)], upm: face.upm, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), true)
    };
    let segoe = load("segoeui.ttf");
    // 'o' の命令が幅を広げる 11 ppem、合成の字の命令が幅を決める大きさ、表を持たない大きさ。
    assert_eq!([width(&segoe, 82, 11), width(&segoe, 983, 12), width(&segoe, 3005, 16)], [Some(7), Some(12), Some(10)]);
    assert_eq!([width(&segoe, 3005, 65), width(&segoe, 82, 129)], [Some(42), None]);
    let sans = load("micross.ttf");
    assert_eq!([width(&sans, 76, 28), width(&sans, 26, 12), width(&sans, 26, 14), width(&sans, 1535, 9)], [Some(7), Some(7), Some(8), Some(5)]);
}

/// classic の幅だけを問う字は、自然な測り方の命令を実行しない。
#[test]
fn a_classic_question_has_no_natural_width() {
    let file = FontFile::parse(&sake_testkit::machine_font("segoeui.ttf").unwrap()).unwrap();
    let hinting = Hinting::of(&file, &file.faces[0], 0, Cell { glyph: 82, ppem: 11 }, false);
    assert!(matches!(hinting, Hinting::Instructed { natural: None, .. }));
    let letter = Letter { units: 100, upm: 256, fixed_average: None, hinting: Hinting::Instructed { classic: None, natural: Some(Natural::Instructed(9)) }, strike: false };
    assert_eq!(advance(letter, grid(30.0), true), Some(9));
}

/// Verdana は hdmx の表が無くても、字の幅が命令の幅になる。値は Windows 実機 (CI の GetGdiCompatibleGlyphMetrics) の幅で、比例の幅と違う。
#[test]
fn verdana_takes_the_widths_of_its_instructions() {
    let file = FontFile::parse(&sake_testkit::machine_font("verdana.ttf").unwrap()).unwrap();
    let face = &file.faces[0];
    let width = |glyph: u16, ppem: u16, natural| {
        let hinting = Hinting::of(&file, face, 0, Cell { glyph, ppem }, natural);
        advance(Letter { units: face.advances[usize::from(glyph)], upm: face.upm, fixed_average: None, hinting, strike: false }, grid(f32::from(ppem)), natural)
    };
    // 「H」13 ppem と「i」20 ppem の classic。
    assert_eq!([width(43, 13, false), width(76, 20, false)], [Some(9), Some(6)]);
    // 「H」13 ppem、「i」20 ppem、「c」16 ppem の自然な測り方。
    assert_eq!([width(43, 13, true), width(76, 20, true), width(70, 16, true)], [Some(9), Some(5), Some(9)]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 命令を持つ面の字は、命令か自然な測り方の決める 1 つの画素の数。比例の書体は em の大きさ以下。
    #[test]
    fn a_letter_takes_the_advance_of_its_face(glyph in 3_u16..300, ppem in 9_u16..32, natural: bool) {
        let file = sake_font::sysface::FontFile::parse(&sake_testkit::machine_font("verdana.ttf").unwrap()).unwrap();
        let on = Faced { file: &file, face: &file.faces[0], index: 0 };
        let units = file.extent(0, glyph).unwrap().width;
        let grid = Grid::new(f32::from(ppem), 1.0, 1.0).unwrap();
        let pixels = letter_pixels(on, grid, natural, Sent { glyph, units }).unwrap();
        let exact = f64::from(units) * f64::from(ppem) / 2048.0;
        prop_assert!((f64::from(pixels) - exact).abs() <= 2.0, "{pixels} {exact}");
    }
}
