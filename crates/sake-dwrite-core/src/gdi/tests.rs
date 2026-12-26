use super::{Grid, Hinting, Letter, advance, line};
use proptest::prelude::*;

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
    let letter = |pixels| Letter { units: 100, upm: 256, fixed_average: None, hinting: Hinting::Instructed(pixels), strike: false };
    assert_eq!(advance(letter(Some(13)), grid(30.0), false), Some(13));
    assert_eq!(advance(letter(Some(13)), grid(30.0), true), None);
    assert_eq!(advance(letter(None), grid(30.0), false), None);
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
    assert_eq!(line(Some(&table()), [2210, 514], 2048, grid(11.0)), Some((11, 2)));
    assert_eq!(line(Some(&table()), [2210, 514], 2048, grid(12.0)), Some((13, 3)));
    assert_eq!(line(None, [220, 36], 256, grid(32.0)), Some((28, 5)));
    assert_eq!(line(Some(&[0, 1]), [220, 36], 256, grid(32.0)), None);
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
        let _ = std::hint::black_box(line(Some(&bytes), [220, 36], 256, grid(pixels)));
    }
}
