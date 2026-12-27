use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::press::Left;
use super::glyph::{self, Toward};
use super::{Part, Shape, Span, dragged, caret, dragged_to, fills, grab, gray, hit, pressed_arrow, pressed_page, resting_arrow, thumb};
use super::press::{END, POSITION, code, first_repeat, next_repeat, word};
use crate::scroll::Range;

fn shapes() -> impl Strategy<Value = Shape> {
    (0i32..300, 0i32..300, any::<bool>()).prop_map(|(width, height, vertical)| Shape { size: Size { width, height }, vertical })
}

fn ranges() -> impl Strategy<Value = Range> {
    (-500i32..500, 0i32..500, 0u32..600, -1000i32..1000).prop_filter_map("範囲に収まる", |(min, more, page, pos)| Range { min, max: min.saturating_add(more), page, pos }.fitted())
}

fn parts() -> impl Strategy<Value = Part> {
    prop_oneof![Just(Part::Less), Just(Part::PageLess), Just(Part::Thumb), Just(Part::PageMore), Just(Part::More)]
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
    fn a_pressed_part_is_painted_inside_itself(shape in shapes(), range in ranges(), part in parts()) {
        let area = pressed_arrow(shape, part).into_iter().map(|(area, _)| area).chain(pressed_page(shape, range, part));
        for run in area {
            let inside = run.right <= run.left || run.bottom <= run.top || (run.left >= 0 && run.top >= 0 && run.right <= shape.size.width.saturating_add(1) && run.bottom <= shape.size.height.saturating_add(1));
            prop_assert!(inside);
        }
    }

    #[test]
    fn only_the_thumb_codes_carry_a_position(part in parts(), pos in any::<i32>()) {
        let sent = word(code(part), pos);
        let carried = matches!(part, Part::Thumb);
        prop_assert_eq!(sent >> 16 != 0, carried && pos.cast_unsigned() << 16 != 0);
        prop_assert_eq!(word(END, pos), END);
        prop_assert_eq!(word(POSITION, pos) & 0xFFFF, POSITION);
    }

    #[test]
    fn glyphs_stay_in_their_box(width in 0i32..60, height in 0i32..60, toward in prop_oneof![Just(Toward::Up), Just(Toward::Down), Just(Toward::Left), Just(Toward::Right)]) {
        for run in glyph::runs(toward, Rect { left: 0, top: 0, right: width, bottom: height }) {
            let inside = run.left >= 0 && run.top >= 0 && run.right <= width && run.bottom <= height;
            prop_assert!(inside);
        }
    }

    #[test]
    fn a_band_covers_the_thickness(shape in shapes(), from in 0i32..300, to in 0i32..300) {
        let band = shape.band(Span { from, to });
        let across = if shape.vertical { band.right.saturating_sub(band.left) } else { band.bottom.saturating_sub(band.top) };
        prop_assert_eq!(across, shape.thickness());
        let along = (shape.along(Point { x: band.left, y: band.top }), shape.along(Point { x: band.right, y: band.bottom }));
        prop_assert_eq!(along, (from, to));
    }

    #[test]
    fn a_grabbed_thumb_stays_where_it_is(shape in shapes(), range in ranges(), x in 0i32..1, y in 0i32..1) {
        let pt = Point { x, y };
        let held = grab(shape, range, pt);
        let at = thumb(shape, range).map_or(shape.along(pt), |span| span.from);
        prop_assert_eq!(dragged_to(shape, range, (pt, held)), dragged(shape, range, at));
    }

    #[test]
    fn only_the_arrows_have_a_resting_box(shape in shapes(), part in parts(), disabled: bool) {
        let arrow = matches!(part, Part::Less | Part::More);
        let drawn = !resting_arrow(shape, part, disabled).is_empty();
        prop_assert!(arrow || !drawn);
        let whole = shape.arrow() < 3 || shape.thickness() < 3 || drawn == arrow;
        prop_assert!(whole);
    }

    #[test]
    fn repeats_come_later_than_now(nanos in 0u64..1_000_000_000_000) {
        let now = kome::Instant::from_nanos(nanos);
        prop_assert!(next_repeat(now) > now);
        prop_assert!(first_repeat(now) > next_repeat(now));
    }

    #[test]
    fn the_caret_stays_inside_the_thumb(shape in shapes(), range in ranges()) {
        if let (Some(area), Some(span)) = (caret(shape, range), thumb(shape, range)) {
            let band = shape.band(span);
            prop_assert!(area.left > band.left && area.top > band.top && area.right < band.right && area.bottom < band.bottom);
        }
    }

    #[test]
    fn gray_pixels_are_the_odd_half(left in 0i32..40, top in 0i32..40, width in 0i32..20, height in 0i32..20) {
        let area = Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        for pixel in gray(area) {
            prop_assert!(pixel.left >= area.left && pixel.right <= area.right && pixel.top >= area.top && pixel.bottom <= area.bottom);
            prop_assert_eq!((pixel.left ^ pixel.top) & 1, 1);
        }
    }

    #[test]
    fn only_a_posted_release_leaves_the_pressed_look(part in parts(), real in any::<bool>(), whole in any::<bool>()) {
        let left = Left::default().released(part, real);
        prop_assert_eq!(left.parts().collect::<Vec<_>>(), if real || part == Part::Thumb { Vec::new() } else { vec![part] });
        prop_assert_eq!(left.redrawn(true), Left::default());
        let kept = left.redrawn(whole);
        prop_assert!(whole || kept.less == left.less && kept.more == left.more && kept.page.is_none());
    }
}

#[test]
fn an_unplaced_range_puts_the_thumb_one_above() {
    let shape = Shape { size: Size { width: 17, height: 100 }, vertical: true };
    let span = thumb(shape, Range { min: 0, max: 0, page: 0, pos: 0 }).map(|span| (span.from, span.to));
    assert_eq!(span, Some((16, 33)));
    assert_eq!(hit(shape, Range::DEFAULT, Point { x: 8, y: 0 }), Some(Part::Less));
}
