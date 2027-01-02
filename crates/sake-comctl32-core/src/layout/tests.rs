//! 帯の中の枠の位置と持てる数の性質。

use super::{Adding, Bench, Capacity, Cut, Images, area, capacities, cell, expanse, frame, holds, inside, next_list, read_capacities, room};
use sake_raster::geom::{Point, Size};
use proptest::prelude::{ProptestConfig, Strategy, prop_assert, prop_assert_eq, proptest};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn every_counted_cell_is_inside_the_strip(cells in 0u32..200, width in 1u32..100, height in 1u32..100) {
        let (wide, high) = expanse(Size { width, height }, cells);
        for index in 0..cells {
            let [left, top, right, bottom] = cell(index, Size { width, height });
            prop_assert!(left < right && top < bottom && right <= wide && bottom <= high);
        }
    }

    #[test]
    fn grown_lists_hold_the_new_images(capacity in 0u32..10_000, more in 0u32..10_000, initial: u32, asked: u32) {
        let Capacity { grow, .. } = capacities(Capacity { initial, grow: asked });
        let held = room(Adding { capacity, count: capacity, more, grow });
        prop_assert!(held >= capacity.saturating_add(more));
        prop_assert_eq!(held == capacity, more == 0);
    }

    #[test]
    fn clipped_rectangles_stay_in_the_strip(at in 0i32..1000, length in -1000i32..1000, limit in 0u32..1000) {
        let Size { width, .. } = inside(Point { x: at, y: at }, Size { width: length, height: length }, Size { width: limit, height: limit });
        prop_assert!(width >= 0 && (width == 0 || i64::from(at).saturating_add(i64::from(width)) <= i64::from(limit)));
    }

    #[test]
    fn handles_never_repeat(steps in 1usize..100) {
        let handles: Vec<u32> = std::iter::successors(next_list(None), |&last| next_list(Some(last))).take(steps).collect();
        prop_assert!(handles.windows(2).all(|pair| pair.first() < pair.last()));
    }

    #[test]
    fn slots_are_the_end_or_an_existing_image(index in (-3i32..20).prop_map(i32::cast_unsigned), count in 0u32..20) {
        match Images(count).slot(index) {
            Some(at) => prop_assert!(at == index && index < count || index == u32::MAX && at == count),
            None => prop_assert!(index >= count),
        }
    }

    #[test]
    fn cells_match_counting_row_by_row(index in 0u32..300, width in 0u32..50, height in 0u32..50) {
        // 一枚ずつ左から右へ並べ、4 枚で次の段へ進む。
        let (mut left, mut top) = (0u32, 0u32);
        for placed in 1..=index {
            left = left.saturating_add(width);
            if placed.checked_rem(4) == Some(0) {
                (left, top) = (0, top.saturating_add(height));
            }
        }
        prop_assert_eq!(cell(index, Size { width, height }), [left, top, left.saturating_add(width), top.saturating_add(height)]);
        let near = |value: u32| i32::try_from(value).unwrap();
        prop_assert_eq!(frame(index, [width, height]), (Point { x: near(left), y: near(top) }, Size { width: near(width), height: near(height) }));
    }

    #[test]
    fn strips_are_the_lowest_that_hold_every_cell(cells in 0u32..100, width in 1u32..50, height in 1u32..50) {
        let lowest = (0..cells).map(|index| cell(index, Size { width, height })[3]).max().unwrap_or(0);
        prop_assert_eq!(expanse(Size { width, height }, cells), (width.saturating_mul(4), lowest));
    }

    #[test]
    fn room_grows_only_when_needed_by_at_least_the_step(capacity in 0u32..40, count in 0u32..40, more in 0u32..40, grow in 0u32..40) {
        let count = count.min(capacity);
        let held = room(Adding { capacity, count, more, grow });
        if count.saturating_add(more) <= capacity {
            prop_assert_eq!(held, capacity);
        } else {
            prop_assert_eq!(held, capacity.saturating_add(more.max(grow)).saturating_add(1));
        }
    }

    #[test]
    fn capacities_round_the_step_up_to_fours(initial: u32, grow in (-200i32..200).prop_map(i32::cast_unsigned)) {
        let Capacity { initial: held, grow: step } = capacities(Capacity { initial, grow });
        let signed = |value: u32| value.cast_signed();
        prop_assert_eq!(held, if signed(initial) < 0 { 0 } else { initial });
        let lowest = (4..).step_by(4).find(|&four| signed(grow) < 4 || four >= grow);
        prop_assert_eq!(Some(step), lowest);
    }

    #[test]
    fn benches_are_replaced_only_by_what_does_not_fit(bench in [-4i32..5, -4i32..5], size in [-4i32..5, -4i32..5]) {
        let fits = size[0] <= bench[0] && size[1] <= bench[1];
        prop_assert_eq!(Bench(bench.into()).grown(size.into()), (!fits).then_some(size.into()));
    }

    #[test]
    fn a_rectangle_fits_when_its_far_edges_are_on_the_strip(x: i32, y: i32, width: i32, height: i32, wide: u32, high: u32) {
        let fits = holds(Point { x, y }, Size { width, height }, Size { width: wide, height: high });
        let right = i128::from(x).saturating_add(i128::from(width));
        let bottom = i128::from(y).saturating_add(i128::from(height));
        prop_assert_eq!(fits, right <= i128::from(wide) && bottom <= i128::from(high));
    }

    #[test]
    fn cut_pictures_fit_in_the_bitmap(width: u32, each in 0u32..5000, step: u32) {
        let cut = Cut { width, each };
        let count = u64::from(cut.pictures());
        let each = u64::from(each);
        if each == 0 {
            prop_assert_eq!(count, 0);
        } else {
            prop_assert!(count.saturating_mul(each) <= u64::from(width) && count.saturating_add(1).saturating_mul(each) > u64::from(width));
        }
        let left = (each.saturating_mul(u64::from(step))).min(u64::from(i32::MAX.cast_unsigned()));
        prop_assert_eq!(u64::try_from(cut.left(step)).ok(), Some(left));
    }

    #[test]
    fn an_area_counts_every_pixel(width in 0u32..200_000, height in 0u32..200_000) {
        let exact = u64::from(width).saturating_mul(u64::from(height)).min(u64::from(u32::MAX));
        prop_assert_eq!(u64::from(area(Size { width, height })), exact);
    }

    #[test]
    fn added_images_are_counted(count: u32, more: u32) {
        let exact = u64::from(count).saturating_add(u64::from(more)).min(u64::from(u32::MAX));
        prop_assert_eq!(u64::from(Images(count).after(more)), exact);
    }

    /// 読んだ並びは、見出しの持てる数を超える直前に帯を伸ばす。
    #[test]
    fn a_read_list_grows_when_the_header_room_runs_out(held in 1_u32..1000, asked in proptest::num::u32::ANY, more in 1_u32..100) {
        let Capacity { initial, grow } = read_capacities(Capacity { initial: held, grow: asked });
        prop_assert_eq!(initial.checked_add(1), Some(held));
        let Capacity { grow: made, .. } = capacities(Capacity { initial: 0, grow: asked });
        prop_assert_eq!(grow, made);
        let count = initial;
        let after = room(Adding { capacity: initial, count, more, grow });
        prop_assert!(after > initial);
    }
}
