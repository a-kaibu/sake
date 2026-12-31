use proptest::prelude::*;

use super::{ELLIPSIS, InkBox, flattened, overhang, sign_layout};
use crate::compose::{Composed, Placed};
use crate::place::{Across, Rise, Row};
use crate::trim::Kept;
use crate::wrap::Line;
use crate::format::{Choice, Design, Format};

fn ink() -> impl Strategy<Value = InkBox> {
    (-100.0_f32..100.0, -100.0_f32..100.0, 0.0_f32..50.0, 0.0_f32..50.0).prop_map(|(left, low, wide, tall)| InkBox { bounds: [left, low, left + wide, low + tall] })
}

proptest! {
    #[test]
    fn every_box_is_inside_the_overhang(boxes in proptest::collection::vec(ink(), 1..5), width in 0.0_f32..100.0) {
        let [left, top, right, bottom] = overhang(&boxes, width);
        for InkBox { bounds: [a, b, c, d] } in boxes {
            prop_assert!(a >= -left - 0.001 && c <= width + right + 0.001);
            prop_assert!(b >= -bottom - 0.001 && d <= top + 0.001);
        }
    }

    #[test]
    fn a_sign_keeps_the_reading_direction_only(reading in 0_u32..2, alignment in 0_u32..3) {
        let mut format = Format::new(1, Vec::new(), Vec::new(), Design { weight: 400, style: 0, stretch: 5, size: 16.0_f32.to_bits() });
        format.choices.set(Choice::Reading, reading);
        format.choices.set(Choice::Text, alignment);
        let layout = sign_layout(2, &format).ok_or_else(|| TestCaseError::fail("no layout"))?;
        prop_assert_eq!(layout.text, vec![ELLIPSIS]);
        prop_assert_eq!(layout.format.choices.get(Choice::Reading), reading);
        prop_assert_eq!(layout.format.choices.get(Choice::Text), 0);
    }

    #[test]
    fn a_flattened_sign_starts_at_the_origin(top in -100.0_f32..100.0, baseline in 0.0_f32..50.0, left in -100.0_f32..100.0) {
        let line = Line { clusters: 1, length: 1, trailing: 0, newline: 0, width: 16.0, whole: 16.0 };
        let row = Row { height: 20.0, baseline, before: 0.0, after: 0.0, shown: true };
        let placed = Placed { line, row, across: Across { left, width: 16.0, whole: 16.0 }, trimmed: false, kept: Kept { head: 1, tail: 1 }, sign: None };
        let flat = flattened(Composed { pieces: Vec::new(), lines: vec![placed], empty: Rise::default(), top, turned: Vec::new() });
        prop_assert_eq!(flat.top.to_bits(), 0);
        prop_assert!(flat.lines.iter().all(|placed| placed.row.baseline.to_bits() == 0 && placed.across.left.to_bits() == 0 && placed.row.height.to_bits() == 20.0_f32.to_bits()));
    }
}
