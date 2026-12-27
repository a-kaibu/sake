use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::glyph::{self, Toward};
use super::{Part, Shape, dragged, fills, hit, thumb};
use crate::scroll::Range;

fn shapes() -> impl Strategy<Value = Shape> {
    (0i32..300, 0i32..300, any::<bool>()).prop_map(|(width, height, vertical)| Shape { size: Size { width, height }, vertical })
}

fn ranges() -> impl Strategy<Value = Range> {
    (-500i32..500, 0i32..500, 0u32..600, -1000i32..1000).prop_filter_map("範囲に収まる", |(min, more, page, pos)| Range { min, max: min.saturating_add(more), page, pos }.fitted())
}

proptest! {
    #[test]
    fn the_thumb_stays_in_the_track(shape in shapes(), range in ranges()) {
        if let Some(span) = thumb(shape, range) {
            prop_assert!(span.from >= shape.arrow().saturating_sub(1));
            prop_assert!(span.to <= shape.length().saturating_sub(shape.arrow()).saturating_add(1));
            prop_assert!(span.from <= span.to);
        }
    }

    #[test]
    fn dragging_answers_a_position_of_the_range(shape in shapes(), range in ranges(), from in -100i32..400) {
        let pos = dragged(shape, range, from);
        let inside = pos == range.pos || (pos >= range.min && pos <= range.max);
        prop_assert!(inside);
    }

    #[test]
    fn points_outside_hit_nothing(shape in shapes(), range in ranges(), x in -50i32..400, y in -50i32..400) {
        let part = hit(shape, range, Point { x, y });
        let outside = x < 0 || y < 0 || x >= shape.size.width || y >= shape.size.height;
        let nothing = !outside || part.is_none();
        prop_assert!(nothing);
    }

    #[test]
    fn a_bar_is_painted_inside_itself(shape in shapes(), range in ranges(), disabled: bool) {
        for (Rect { left, top, right, bottom }, _) in fills(shape, range, disabled) {
            if right > left && bottom > top {
                let inside = left >= 0 && top >= 0 && right <= shape.size.width.saturating_add(1) && bottom <= shape.size.height.saturating_add(1);
                prop_assert!(inside);
            }
        }
    }

    #[test]
    fn glyphs_stay_in_their_box(width in 0i32..60, height in 0i32..60, toward in prop_oneof![Just(Toward::Up), Just(Toward::Down), Just(Toward::Left), Just(Toward::Right)]) {
        for run in glyph::runs(toward, Rect { left: 0, top: 0, right: width, bottom: height }) {
            let inside = run.left >= 0 && run.top >= 0 && run.right <= width && run.bottom <= height;
            prop_assert!(inside);
        }
    }
}

#[test]
fn an_unplaced_range_puts_the_thumb_one_above() {
    let shape = Shape { size: Size { width: 17, height: 100 }, vertical: true };
    let span = thumb(shape, Range { min: 0, max: 0, page: 0, pos: 0 }).map(|span| (span.from, span.to));
    assert_eq!(span, Some((16, 33)));
    assert_eq!(hit(shape, Range::DEFAULT, Point { x: 8, y: 0 }), Some(Part::Less));
}
