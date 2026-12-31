//! 変換の下の筆の性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::*;
use crate::matrix::Matrix;

proptest! {
    #[test]
    fn a_brush_moves_only_by_whole_pixels(x in -100_i32..100, y in -100_i32..100, half: bool, scaled: bool, color: u32) {
        let shift = Real::from_int(x) + if half { Real::HALF } else { Real::ZERO };
        let side = Real::from_int(if scaled { 2 } else { 1 });
        let world = Matrix::of([side, Real::ZERO, Real::ZERO, side, shift, Real::from_int(y)]);
        let brush = Brush::Solid { color };
        prop_assert_eq!(brush.under(&world), (!half && !scaled).then(|| brush.clone()));
    }
}
