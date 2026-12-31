//! 欄の場所の性質。

use proptest::prelude::*;
use sake_winapi::word::Word;

use super::{Shape, shape};

proptest! {
    #[test]
    fn prop_the_fields_follow_the_pointers(wide in any::<bool>()) {
        let (width, cone, values, scalers, shift) = if wide { (Word::Wide, 8, 56, 120, 8) } else { (Word::Narrow, 4, 52, 92, 0) };
        let shape = shape(width);
        prop_assert_eq!(Shape::listener_cone(), 48);
        prop_assert_eq!(shape.emitter_vectors(), cone);
        prop_assert_eq!(shape.emitter_values(), values);
        prop_assert_eq!(shape.emitter_scalers(), scalers);
        prop_assert_eq!(shape.answers_shift(), shift);
        prop_assert_eq!(shape.emitter_pointer(5).saturating_add(shape.pointer), shape.emitter_scalers());
        prop_assert_eq!(shape.settings_counts(), shift.saturating_add(8));
        prop_assert_eq!(shape.curve_count(), shape.pointer);
    }
}
