//! 文字の置き場所を、整数で計算した答えと照らす。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::{Advanced, Grid, bitmapped, designed, pens, runs};
use crate::{Refused, Unmeasured};

/// 4 分の 1 画素の数 `quarters` の数。単精度で正確。
fn quarter(quarters: i32) -> Real {
    Real::from_int(quarters) * Real::of(0.25)
}

/// 4 分の 1 画素の数を、半分は大きい方へ丸めた画素。
fn rounded(quarters: i32) -> i32 {
    quarters.strict_add(2).div_euclid(4)
}

#[test]
fn only_an_upright_even_scale_is_placed() {
    let [one, zero, two] = [Real::ONE, Real::ZERO, Real::of(2.0)];
    assert_eq!(Grid::of([two, zero, zero, two, one, zero]), Ok(Grid { scale: two, shift: [one, zero] }));
    let refused = Err(Refused::Unmeasured(Unmeasured::Text));
    for matrix in [[one, zero, zero, two, zero, zero], [one, one, zero, one, zero, zero], [one, zero, one, one, zero, zero], [one.minus(), zero, zero, one.minus(), zero, zero], [zero; 6], [one, zero, zero, one, Real::of(f32::NAN), zero]] {
        assert_eq!(Grid::of(matrix), refused, "{matrix:?}");
    }
}

/// 実機の MS Gothic の 13 の大きさの二字: 2 に置くと 2 と 9、右から左の 18 からは 12 と 5。
#[test]
fn the_measured_places() {
    let grid = Grid { scale: Real::ONE, shift: [Real::ZERO; 2] };
    let half = Advanced { advance: Real::of(6.5), along: Real::ZERO, up: Real::ZERO };
    let origin = |x: f32| [Real::of(x), Real::of(12.0)];
    assert_eq!(pens(grid, origin(2.0), false, &[half; 2]), [[2, 12], [9, 12]]);
    assert_eq!(pens(grid, origin(18.0), true, &[half; 2]), [[12, 12], [5, 12]]);
    assert_eq!(designed(128, 256, Real::of(13.0)), Real::of(6.5));
}

#[test]
fn a_bitmap_needs_a_strike_and_no_smoothing() {
    for behavior in 0..16_u16 {
        assert_eq!(bitmapped(Some(behavior), true), ![2, 3, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].contains(&behavior), "{behavior}");
        assert!(!bitmapped(Some(behavior), false));
    }
    assert!(!bitmapped(None, true));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn places_match_whole_quarters(
        scale in 1..4_i32,
        shift in [-40..40_i32, -40..40_i32],
        origin in [-400..400_i32, -400..400_i32],
        right_to_left in any::<bool>(),
        glyphs in prop::collection::vec((-40..80_i32, -12..12_i32, -12..12_i32), 0..8),
    ) {
        let grid = Grid { scale: Real::from_int(scale), shift: shift.map(quarter) };
        let given: Vec<Advanced> = glyphs.iter().map(|&(advance, along, up)| Advanced { advance: quarter(advance), along: quarter(along), up: quarter(up) }).collect();
        let mut run = 0_i32;
        let expected: Vec<[i32; 2]> = glyphs.iter().map(|&(advance, along, up)| {
            let [x, y] = origin;
            let [dx, dy] = shift;
            let before = run;
            run = run.strict_add(advance);
            let across = if right_to_left { x.strict_sub(run).strict_sub(along) } else { x.strict_add(before).strict_add(along) };
            [rounded(across.strict_mul(scale).strict_add(dx)), rounded(y.strict_sub(up).strict_mul(scale).strict_add(dy))]
        }).collect();
        prop_assert_eq!(pens(grid, origin.map(quarter), right_to_left, &given), expected);
    }

    #[test]
    fn a_size_is_rounded_half_up(quarters in -40..400_i32, scale in 1..4_i32) {
        let grid = Grid { scale: Real::from_int(scale), shift: [Real::ZERO; 2] };
        prop_assert_eq!(grid.ppem(quarter(quarters)), u32::try_from(rounded(quarters.strict_mul(scale))).unwrap_or(0));
    }

    #[test]
    fn runs_cover_exactly_the_lit_dots(width in 0..20_u8, height in 0..6_u8, bits in prop::collection::vec(any::<bool>(), 120), at in [-30..30_i32, -30..30_i32]) {
        let lit = |x: u8, y: u8| bits[usize::from(y).strict_mul(20).strict_add(usize::from(x))];
        let mut covered = Vec::new();
        for [left, top, right, bottom] in runs([width, height], at, lit) {
            prop_assert_eq!(bottom, top.strict_add(1));
            prop_assert!(left < right);
            covered.extend((left..right).map(|x| [x, top]));
        }
        let mut expected = Vec::new();
        for y in 0..height {
            for x in 0..width {
                if lit(x, y) {
                    expected.push([at[0].strict_add(i32::from(x)), at[1].strict_add(i32::from(y))]);
                }
            }
        }
        prop_assert_eq!(covered, expected);
    }
}
