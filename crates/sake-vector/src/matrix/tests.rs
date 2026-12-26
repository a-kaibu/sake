//! 行列の計算の性質。

use proptest::prelude::*;

use super::{IDENTITY, Matrix, inverse, leaning, product, rotation, sine_cosine};
use crate::real::Real;

/// 有限の小さい整数の数。単精度で正確。
fn small() -> impl Strategy<Value = Real> {
    (-64..64_i32).prop_map(Real::from_int)
}

/// `left` と `right` の差が `room` より小さいか。
fn near(left: Real, right: Real, room: f32) -> bool {
    (left - right).abs().below(Real::of(room))
}

/// 点 (`x`, `y`) を `matrix` で移した点。
fn moved([a, b, c, d, e, f]: Matrix, [x, y]: [Real; 2]) -> [Real; 2] {
    [a * x + c * y + e, b * x + d * y + f]
}

proptest! {
    #[test]
    fn sine_and_cosine_are_on_the_unit_circle(angle in 0..=360_i32) {
        let (sine, cosine) = sine_cosine(Real::from_int(angle));
        prop_assert!(near(sine * sine + cosine * cosine, Real::ONE, 1e-5));
    }

    #[test]
    fn a_rotation_keeps_its_center(angle in -720..720_i32, x in small(), y in small()) {
        let [across, down] = moved(rotation(Real::from_int(angle), x, y), [x, y]);
        prop_assert!(near(across, x, 1e-3) && near(down, y, 1e-3));
    }

    #[test]
    fn the_identity_does_not_change_a_product(entries in [small(), small(), small(), small(), small(), small()]) {
        prop_assert_eq!(product(entries, IDENTITY), entries);
        prop_assert_eq!(product(IDENTITY, entries), entries);
    }

    #[test]
    fn a_leaning_keeps_its_center(along in small(), down in small(), x in small(), y in small()) {
        let [across, lower] = moved(leaning(along, down, x, y), [x, y]);
        prop_assert!(near(across, x, 1e-2) && near(lower, y, 1e-2));
    }

    #[test]
    fn an_inverse_undoes_a_scale_and_a_shift(shift in [small(), small()], power in 0..4_u32) {
        let scale = Real::of(1.0 / 8.0) * Real::from_int(1_i32 << power);
        let [dx, dy] = shift;
        let matrix = [scale, Real::ZERO, Real::ZERO, scale, dx, dy];
        let back = inverse(matrix);
        prop_assert!(back.is_some());
        if let Some(back) = back {
            prop_assert_eq!(product(matrix, back), IDENTITY);
        }
    }
}
