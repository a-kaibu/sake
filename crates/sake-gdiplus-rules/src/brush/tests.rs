//! 変換の下の筆の性質。

use proptest::prelude::*;
use sake_vector::real::Real;

use super::*;
use crate::matrix::Matrix;

proptest! {
    #[test]
    fn only_pictures_and_ramps_follow_the_world(x in -100_i32..100, sheet: u32, color: u32) {
        let world = Matrix::of([Real::ONE, Real::ZERO, Real::ZERO, Real::ONE, Real::from_int(x), Real::ZERO]);
        let solid = Brush::Solid { color };
        prop_assert_eq!(solid.under(&world), solid);
        let texture = Brush::Texture(Texture { image: Image::of(sheet), wrap: 0, matrix: Matrix::IDENTITY });
        prop_assert_eq!(texture.under(&world), Brush::Texture(Texture { image: Image::of(sheet), wrap: 0, matrix: world }));
    }
}
