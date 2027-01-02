//! ペンの値の性質。

use proptest::prelude::*;

use super::*;
use super::dash::Dash;
use super::ends::Ends;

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

    #[test]
    fn a_setter_changes_only_its_value(color: u32, width: u32, unit in prop_oneof![0_u32..9, any::<u32>()]) {
        let Some(first) = Pen::of(Spec { color: 1, width: Real::ONE, unit: WORLD }) else { return Ok(()) };
        let width = Real::from_bits(width);
        let mut pen = first;
        pen.set_color(color);
        pen.set_width(width);
        prop_assert_eq!((pen.color(), pen.stored_width().bits(), pen.unit()), (color, width.bits(), WORLD));
        let allowed = Pen::of(Spec { color, width, unit }).is_some();
        prop_assert_eq!(pen.set_unit(unit), allowed);
        prop_assert_eq!(pen.unit(), if allowed { unit } else { WORLD });
        prop_assert_eq!((pen.color(), pen.stored_width().bits()), (color, width.bits()));
    }

    #[test]
    fn the_compound_keeps_ordered_marks(marks in proptest::collection::vec(-0.5_f32..1.5, 0..8), width in 1_i32..40) {
        let values: Vec<Real> = marks.iter().map(|&mark| Real::of(mark)).collect();
        let mut compound = compound::Compound::default();
        let ordered = marks.windows(2).all(|pair| !matches!(pair, [first, next] if next < first));
        let accepted = marks.len() >= 2 && marks.len().is_multiple_of(2) && marks.iter().all(|mark| (0.0..=1.0).contains(mark)) && ordered;
        prop_assert_eq!(compound.set(values.clone()), accepted);
        prop_assert_eq!(compound.marks(), if accepted { values.as_slice() } else { &[] });
        prop_assert_eq!(compound.bands(Real::from_int(width)).len(), compound.marks().len() / 2);
    }

    #[test]
    fn the_ends_keep_what_is_set(start in 0_u32..8, finish in 0_u32..8, join in 0_u32..8, cap: u32, miter: u32, thin: bool) {
        let miter = Real::from_bits(miter);
        let mut ends = Ends::default();
        prop_assert!(ends.drawable(thin));
        ends.set_dash(cap);
        prop_assert_eq!(ends.dash, if cap == 2 || cap == 3 { cap } else { 0 });
        ends.set_miter(miter);
        prop_assert_eq!(ends.miter.bits(), if miter.below(Real::ONE) { Real::ONE.bits() } else { miter.bits() });
        (ends.start, ends.finish, ends.join) = (start, finish, join);
        let plain = start == 0 && finish == 0 && join == 0 && ends.miter.equals(Real::of(10.0));
        prop_assert_eq!(ends.drawable(thin), plain || thin && start < 4 && finish < 4 && join < 4);
    }
}

proptest! {
    #[test]
    fn a_dash_style_carries_its_lengths(styles in proptest::collection::vec(0_u32..8, 1..6)) {
        let mut dash = Dash::SOLID;
        for style in styles {
            let before = dash.clone();
            dash.set_style(style);
            match style {
                0..=4 => {
                    prop_assert_eq!(dash.style(), style);
                    prop_assert_eq!(dash.dashed(), style != 0);
                    prop_assert_eq!(dash.lengths().is_empty(), style == 0);
                }
                5 => prop_assert_eq!(dash.lengths(), before.lengths()),
                _ => prop_assert_eq!(&dash, &before),
            }
        }
    }

    #[test]
    fn only_positive_dashes_are_taken(lengths in proptest::collection::vec(-2.0_f32..4.0, 0..5), offset in any::<u32>()) {
        let mut dash = Dash::SOLID;
        let bits: Vec<u32> = lengths.iter().map(|length| length.to_bits()).collect();
        let taken = dash.set_lengths(bits.clone());
        prop_assert_eq!(taken, !lengths.is_empty() && lengths.iter().all(|&length| length > 0.0));
        prop_assert_eq!(dash.lengths(), if taken { bits.as_slice() } else { &[] });
        prop_assert_eq!(dash.style(), if taken { 5 } else { 0 });
        dash.set_offset(Real::from_bits(offset));
        prop_assert_eq!(dash.offset().bits(), offset);
    }
}

proptest! {
    #[test]
    fn the_spans_stay_inside_the_line(style in 1_u32..5, width in 1.6_f32..8.0, length in 0.0_f32..500.0, offset in -9.0_f32..9.0) {
        let mut dash = Dash::SOLID;
        dash.set_style(style);
        dash.set_offset(Real::of(offset));
        let spans = dash.spans(Real::of(width), Real::of(length)).ok_or_else(|| TestCaseError::fail("区間"))?;
        let mut last = Real::ZERO;
        for [start, end] in spans {
            prop_assert!(last.at_most(start) && start.below(end) && end.at_most(Real::of(length)));
            last = end;
        }
    }
}
