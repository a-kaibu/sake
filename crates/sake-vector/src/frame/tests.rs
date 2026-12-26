//! 長方形の縁の性質。

use proptest::prelude::*;

use super::{banded, hoop, squared};
use crate::rail::Join;
use crate::real::{Double, Real};

/// 小さい正の整数。
fn length() -> impl Strategy<Value = i32> {
    1..64_i32
}

proptest! {
    #[test]
    fn a_band_has_an_inside_only_when_the_line_fits(sides in [length(), length()], width in length()) {
        let [across, down] = sides;
        let rect = [Real::ZERO, Real::ZERO, Real::from_int(across), Real::from_int(down)];
        let fits = width < across && width < down;
        for join in [Join::Bevel, Join::Round] {
            prop_assert_eq!(banded(rect, Real::from_int(width), join).len(), if fits { 2 } else { 1 });
        }
        prop_assert_eq!(hoop(rect, Real::ONE, Real::from_int(width)).len(), if fits { 2 } else { 1 });
    }

    #[test]
    fn a_sharp_corner_needs_a_limit_of_root_two(bits in any::<u64>()) {
        let limit = Double::from_bits(bits);
        let expected = f64::from_bits(bits) >= 2.0_f64.sqrt();
        prop_assert_eq!(squared(Join::Miter(limit)), expected);
        prop_assert_eq!(squared(Join::MiterOrBevel(limit)), expected);
        prop_assert!(!squared(Join::Bevel) && !squared(Join::Round));
    }
}
