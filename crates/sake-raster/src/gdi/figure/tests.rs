use proptest::prelude::*;

use super::super::arc::Turn;
use super::super::region::Area;
use super::{Figure, Segment, whole};

proptest! {
    #[test]
    fn flattening_leaves_lines_alone(points in prop::collection::vec((-500_i64..500, -500_i64..500), 1..9), closed: bool) {
        let spots: Vec<(i64, i64)> = points.into_iter().map(whole).collect();
        let figure = Figure::polyline(&spots, closed).unwrap();
        prop_assert_eq!(&figure.flattened(), &figure);
        let mut outline = spots.clone();
        outline.extend(closed.then_some(spots[0]));
        prop_assert_eq!(figure.outline(), outline);
    }

    #[test]
    fn a_shape_turned_round_covers_the_same_box(left in -90_i64..90, top in -90_i64..90, width in 2_i64..80, height in 2_i64..80, corner in (1_i32..40, 1_i32..40)) {
        let area = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        let bounds = |figure: &Figure| {
            let outline = figure.outline();
            let (x, y) = (outline.iter().map(|at| at.0), outline.iter().map(|at| at.1));
            (x.clone().min(), y.clone().min(), x.max(), y.max())
        };
        let frame = (Some(left.saturating_mul(16)), Some(top.saturating_mul(16)), Some(area.right.saturating_sub(1).saturating_mul(16)), Some(area.bottom.saturating_sub(1).saturating_mul(16)));
        for turn in [Turn::Counterclockwise, Turn::Clockwise] {
            for figure in [Figure::rectangle(area, turn), Figure::ellipse(area, turn).unwrap(), Figure::round_rect(area, corner, turn)] {
                prop_assert!(figure.closed);
                prop_assert_eq!(bounds(&figure), frame);
            }
        }
    }
}

#[test]
fn an_empty_box_has_no_ellipse_or_arc() {
    let area = Area { left: 3, top: 4, right: 3, bottom: 9 };
    assert_eq!(Figure::ellipse(area, Turn::Counterclockwise), None);
    assert_eq!(Figure::arc(area, ((0, 0), (1, 1)), Turn::Clockwise, super::Slice::Pie), None);
    assert_eq!(Segment::Line((1, 2)).end(), (1, 2));
}
