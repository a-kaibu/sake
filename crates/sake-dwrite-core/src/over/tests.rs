use proptest::prelude::*;

use super::{InkBox, object_box, overhang};
use crate::drawing::Stood;

fn ink() -> impl Strategy<Value = InkBox> {
    (-100.0_f32..100.0, -100.0_f32..100.0, 0.0_f32..50.0, 0.0_f32..50.0).prop_map(|(left, top, wide, tall)| InkBox { bounds: [left, top, left + wide, top + tall] })
}

proptest! {
    #[test]
    fn every_box_is_inside_the_overhang(boxes in proptest::collection::vec(ink(), 1..5), width in 0.0_f32..100.0, height in 0.0_f32..100.0) {
        let [left, top, right, bottom] = overhang(&boxes, [width, height]);
        for InkBox { bounds: [a, b, c, d] } in boxes {
            prop_assert!(-left <= a + 0.001);
            prop_assert!(-top <= b + 0.001);
            prop_assert!(c <= width + right + 0.001);
            prop_assert!(d <= height + bottom + 0.001);
        }
    }

    #[test]
    fn no_ink_is_the_origin(width in 0.0_f32..100.0, height in 0.0_f32..100.0) {
        let found = overhang(&[], [width, height]).map(f32::to_bits);
        let expected = [0.0, -0.0, -0.0 - width, 0.0 - height].map(f32::to_bits);
        prop_assert_eq!(found, expected);
    }

    #[test]
    fn an_object_without_overhang_is_its_own_box(x in -100.0_f32..100.0, y in -100.0_f32..100.0, width in 0.0_f32..50.0, height in 0.0_f32..50.0) {
        let stood = Stood { object: 1, sign: false, corner: [x, y], sides: [width, height] };
        prop_assert_eq!(object_box(&stood, [0.0; 4]).bounds, [x, y, x + width, y + height]);
    }
}
