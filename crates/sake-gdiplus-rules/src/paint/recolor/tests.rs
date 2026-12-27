use super::{ColorKey, Grays, Matrix5, Recolor};
use proptest::prelude::*;
use sake_vector::real::Real;

/// 対角が `diagonal` で、他は 0 の行列。
fn scaled(diagonal: Real) -> Matrix5 {
    std::array::from_fn(|at| if at % 6 == 0 { diagonal } else { Real::ZERO })
}

proptest! {
    #[test]
    fn the_unit_matrix_keeps_every_colour(pixel: u32) {
        let unit = scaled(Real::ONE);
        prop_assert_eq!(Recolor { matrix: &unit, grays: Grays::Matrix }.apply(pixel), pixel);
    }

    #[test]
    fn out_of_range_results_are_held(pixel: u32) {
        let (high, low) = (scaled(Real::from_int(1000)), scaled(Real::from_int(-1)));
        let full = Recolor { matrix: &high, grays: Grays::Matrix }.apply(pixel);
        let expected = pixel.to_le_bytes().map(|was| if was == 0 { 0 } else { u8::MAX });
        prop_assert_eq!(full.to_le_bytes(), expected);
        prop_assert_eq!(Recolor { matrix: &low, grays: Grays::Matrix }.apply(pixel), 0);
    }

    #[test]
    fn grays_are_kept_or_take_their_own_matrix(value: u8, alpha: u8) {
        let pixel = u32::from_le_bytes([value, value, value, alpha]);
        let (none, unit) = (scaled(Real::ZERO), scaled(Real::ONE));
        prop_assert_eq!(Recolor { matrix: &none, grays: Grays::Kept }.apply(pixel), pixel);
        prop_assert_eq!(Recolor { matrix: &none, grays: Grays::Other(&unit) }.apply(pixel), pixel | 0xff00_0000);
    }
}

/// 不透明度を半分にすると、奇数の値の半分は大きい方へ丸まる。
#[test]
fn halves_round_up() {
    let mut matrix = scaled(Real::ONE);
    if let Some(alpha) = matrix.get_mut(18) {
        *alpha = Real::HALF;
    }
    let got = [255, 127, 51, 1].map(|alpha: u32| Recolor { matrix: &matrix, grays: Grays::Matrix }.apply(alpha << 24) >> 24);
    assert_eq!(got, [128, 64, 26, 1]);
}

proptest! {
    #[test]
    fn a_key_clears_only_the_alpha_of_colours_inside_it(low: u32, high: u32, pixel: u32) {
        let key = ColorKey { low, high };
        let inside = [0, 8, 16].iter().all(|shift| ((low >> shift) & 0xff..=(high >> shift) & 0xff).contains(&((pixel >> shift) & 0xff)));
        prop_assert_eq!(key.keyed(pixel), if inside { pixel & 0x00ff_ffff } else { pixel });
        prop_assert!(!inside || key.ordered());
    }

    #[test]
    fn a_key_of_one_colour_matches_that_colour(pixel: u32, alpha: u8) {
        let key = ColorKey { low: pixel, high: pixel };
        let other = (pixel & 0x00ff_ffff) | u32::from(alpha) << 24;
        prop_assert!(key.ordered());
        prop_assert_eq!(key.keyed(other), pixel & 0x00ff_ffff);
    }
}
