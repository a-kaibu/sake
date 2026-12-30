//! ペンの値の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_pen_answers_from_its_color_width_and_unit(color: u32, width: u32, unit in prop_oneof![0_u32..8, any::<u32>()], dots in 1_i32..8) {
        let width = Real::from_bits(width);
        let dots = Real::from_int(dots);
        let taken = Pen::of(Spec { color, width, unit });
        prop_assert_eq!(taken.is_some(), unit == WORLD || (PIXEL..=LAST_UNIT).contains(&unit));
        if let Some(pen) = taken {
            prop_assert_eq!(pen.color(), color);
            prop_assert_eq!(pen.is_opaque(), color >> 24 == 0xff);
            let used = if width.below(Real::ZERO) { Real::ONE } else { width };
            prop_assert_eq!(pen.width().bits(), used.bits());
            prop_assert_eq!(pen.scales(), unit == WORLD);
            prop_assert_eq!(pen.widens(), unit == WORLD || unit == PIXEL);
            prop_assert_eq!(pen.dots(dots).bits(), Length { value: used, unit }.stroked(dots).bits());
            let nib = pen.nib(dots);
            prop_assert_eq!((nib.thickness.bits(), nib.width.bits(), nib.scales, nib.opaque, nib.widens), (pen.dots(dots).bits(), used.bits(), pen.scales(), pen.is_opaque(), pen.widens()));
        }
    }
}
