use super::{Blend, Boxed, Laid, Pair, Span, Taken, covered, laid, whole_rect};
use crate::matrix::Matrix;
use proptest::prelude::*;
use sake_vector::real::Real;

/// 始まり `corner` の、`source` 画素を `dest` 画素にする対応。
fn span(corner: i32, source: u32, dest: u32) -> Span {
    placed(Laid { start: Real::from_int(corner), length: Real::from_int(dest.cast_signed()) }, Taken { origin: 0, length: source })
}

/// 表せる大きさの対応。
fn placed(laid: Laid, taken: Taken) -> Span {
    let Some(span) = Span::new(laid, taken) else { panic!("表せない対応") };
    span
}

/// 始まりから `offset` 番目の描く先の画素。
fn shifted(corner: i32, offset: u32) -> Option<u32> {
    u32::try_from(i64::from(corner).checked_add(i64::from(offset))?).ok()
}

proptest! {
    #[test]
    fn a_centred_span_maps_pixel_centres(corner in 1i32..500, side in 1u32..2000, offset in 0u32..2000) {
        let laid = Laid { start: Real::from_int(corner), length: Real::from_int(side.cast_signed()) };
        let Some(centred) = Span::centred(laid, Taken { origin: 0, length: side }) else { return Ok(()) };
        let (first, end) = centred.pixels();
        prop_assert_eq!((first, end), (i64::from(corner), i64::from(corner).saturating_add(i64::from(side))));
        // 同じ大きさなら、ずらしても画素をそのまま写す。
        let Some(pixel) = shifted(corner, offset) else { return Ok(()) };
        prop_assert_eq!(centred.nearest(pixel), (offset < side).then_some(i64::from(offset)));
        prop_assert_eq!(centred.blend(pixel), (offset < side).then_some(Blend { first: i64::from(offset), weight: 0 }));
    }

    #[test]
    fn the_same_size_copies_each_pixel(corner in 0i32..500, side in 1u32..5000, offset in 0u32..5000) {
        let Some(pixel) = shifted(corner, offset) else { return Ok(()) };
        let want = (offset < side).then_some(i64::from(offset));
        prop_assert_eq!(span(corner, side, side).nearest(pixel), want);
        let blend = span(corner, side, side).blend(pixel);
        prop_assert_eq!(blend, want.map(|at| Blend { first: at, weight: 0 }));
    }

    #[test]
    fn the_nearest_pixel_is_inside_and_does_not_go_back(corner in 0i32..500, source in 1u32..2000, dest in 1u32..2000, offset in 0u32..2000) {
        let span = span(corner, source, dest);
        let Some((here, next)) = shifted(corner, offset).zip(shifted(corner, offset.saturating_add(1))) else { return Ok(()) };
        let (here, next) = (span.nearest(here), span.nearest(next));
        prop_assert!(here.is_none_or(|at| at >= 0 && at <= i64::from(source)));
        if let (Some(here), Some(next)) = (here, next) {
            prop_assert!(here <= next);
        }
    }

    #[test]
    fn outside_the_drawn_side_nothing_is_read(corner in 100i32..200, source in 1u32..100, dest in 1u32..100, pixel in 0u32..100) {
        prop_assert_eq!(span(corner, source, dest).nearest(pixel), None);
        prop_assert_eq!(span(corner, source, dest).blend(pixel), None);
    }

    #[test]
    fn a_blend_stays_between_its_two_colours(first: u32, next: u32, weight: u8) {
        let mixed = Blend { first: 0, weight }.mix(Pair { first, next });
        for ((low, high), got) in first.to_le_bytes().into_iter().zip(next.to_le_bytes()).zip(mixed.to_le_bytes()) {
            prop_assert!(got >= low.min(high) && got <= low.max(high));
        }
        prop_assert_eq!(Blend { first: 0, weight: 0 }.mix(Pair { first, next }), first);
    }

    #[test]
    fn only_whole_rectangles_are_taken(rect in proptest::array::uniform4(-1000i32..1000)) {
        prop_assert_eq!(whole_rect(rect.map(Real::from_int)), Some(rect));
        prop_assert_eq!(whole_rect(rect.map(|value| Real::from_int(value) + Real::HALF)), None);
    }
}

/// 7 画素を 10 画素に伸ばすと、ちょうど半分に見える 5 番目の画素は、固定小数点の進みが小さいので手前を取る。
#[test]
fn a_tie_is_decided_by_the_fixed_point_step() {
    assert_eq!((0..10).map(|at| span(0, 7, 10).nearest(at)).collect::<Vec<_>>(), [0, 1, 1, 2, 3, 3, 4, 5, 6, 6].map(Some));
}

/// 4 画素を 12 画素に伸ばすと、始まりが 2 の絵は最初の画素の位置が 0 より少し手前になり、始まりが 0 の絵はちょうど 0 になる。
#[test]
fn the_start_of_the_drawn_side_shifts_the_position() {
    assert_eq!(span(0, 4, 12).blend(0), Some(Blend { first: 0, weight: 0 }));
    assert_eq!(span(2, 4, 12).blend(2), Some(Blend { first: -1, weight: 255 }));
}

/// 元の範囲の始まりは位置をそのまま後ろへずらし、範囲の中かどうかはそこから数える。
#[test]
fn the_source_origin_moves_every_position() {
    let part = placed(Laid { start: Real::from_int(0), length: Real::from_int(4) }, Taken { origin: 3, length: 2 });
    assert_eq!((0..4).map(|at| part.nearest(at)).collect::<Vec<_>>(), [3, 4, 4, 5].map(Some));
    assert_eq!([2, 3, 4, 5].map(|index| part.covers(index)), [false, true, true, false]);
}

/// 同じ 7→10 画素でも、縦はちょうど半分に見える行で奥を取る。
#[test]
fn a_row_tie_goes_up() {
    assert_eq!((0..10).map(|at| span(0, 7, 10).nearest_row(at)).collect::<Vec<_>>(), [0, 1, 1, 2, 3, 4, 4, 5, 6, 6].map(Some));
}

proptest! {
    #[test]
    fn rows_of_the_same_size_copy(corner in 0i32..500, side in 1u32..5000, offset in 0u32..5000) {
        let Some(pixel) = shifted(corner, offset) else { return Ok(()) };
        let want = (offset < side).then_some(i64::from(offset));
        prop_assert_eq!(span(corner, side, side).nearest_row(pixel), want);
    }
}

/// 始まりに端数があると、描く画素は始まり以上で終わりより手前のもの。
#[test]
fn a_fractional_start_covers_the_pixels_inside() {
    let span = placed(Laid { start: Real::of(3.25), length: Real::of(2.5) }, Taken { origin: 0, length: 5 });
    assert_eq!(span.pixels(), (4, 6));
    assert!(!span.copies());
    assert_eq!([3, 4, 5, 6].map(|at| span.nearest(at).is_some()), [false, true, true, false]);
}

proptest! {
    #[test]
    fn a_moved_side_of_the_same_length_is_a_copy_only_when_whole(start in 0i32..1000, side in 1u32..1000) {
        let whole = placed(Laid { start: Real::from_int(start), length: Real::from_int(side.cast_signed()) }, Taken { origin: 0, length: side });
        let moved = placed(Laid { start: Real::from_int(start) + Real::HALF, length: Real::from_int(side.cast_signed()) }, Taken { origin: 0, length: side });
        prop_assert!(whole.copies());
        prop_assert!(!moved.copies());
    }

    #[test]
    fn any_bits_are_answered(start: u32, length: u32, pixel in 0u32..5000, source in 1u32..100) {
        let laid = Laid { start: Real::from_bits(start), length: Real::from_bits(length) };
        if let Some(span) = Span::new(laid, Taken { origin: 0, length: source }) {
            let (first, end) = span.pixels();
            let inside = (first..end).contains(&i64::from(pixel));
            prop_assert_eq!(span.blend(pixel).is_some(), inside);
        }
    }
}

proptest! {
    #[test]
    fn without_a_transform_the_given_rectangle_is_covered(rect in (-500i32..500, -500i32..500, 1i32..500, 1i32..500)) {
        let rect = Boxed { x: rect.0, y: rect.1, width: rect.2, height: rect.3 };
        let Some([along, upright]) = laid(&Matrix::IDENTITY, rect) else { panic!("恒等の変換を置けない") };
        let source = Taken { origin: 0, length: 7 };
        prop_assert_eq!(covered(placed(along, source), placed(upright, source)), Some(rect));
    }

    #[test]
    fn a_turned_or_mirrored_transform_is_not_laid(shear in 1i32..100, flip in any::<bool>()) {
        let amount = Real::from_int(shear);
        let placing = if flip { Matrix { m11: amount.minus(), ..Matrix::IDENTITY } } else { Matrix { m12: amount, ..Matrix::IDENTITY } };
        let refused = laid(&placing, Boxed { x: 0, y: 0, width: 1, height: 1 }).is_none();
        prop_assert!(refused);
    }
}

proptest! {
    #[test]
    fn a_copy_never_leaves_its_source(origin in -20_i32..20, length in 1_u32..40) {
        let laid = Laid { start: Real::from_int(3), length: Real::from_int(length.cast_signed()) };
        let span = Span::new(laid, Taken { origin, length });
        prop_assert!(span.is_some_and(|span| !span.strays()));
    }
}
