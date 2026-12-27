use proptest::prelude::*;

use super::*;

fn view() -> impl Strategy<Value = View> {
    (0u32..50, 0u32..12, 1u32..40, 0u32..30).prop_map(|(top, page, row, head)| View { top, page, row, head })
}

proptest! {
    #[test]
    fn a_row_is_one_pixel_taller_than_the_text(height in 0i32..200) {
        prop_assert_eq!(RowHeight::of_text(height).0, height.unsigned_abs().saturating_add(1));
    }

    #[test]
    fn a_point_finds_the_row_drawn_there(view in view(), y in -100i32..600, count in 0u32..80) {
        match view.item_at(y, count) {
            Some(item) => {
                let [_, top, _, bottom] = view.bounds(item, &[]);
                prop_assert!(item < count && top.cast_signed() <= y && y < bottom.cast_signed());
            }
            None => prop_assert!(u32::try_from(y).ok().and_then(|y| y.checked_sub(view.head)).is_none_or(|y| y.checked_div(view.row).is_some_and(|row| row.saturating_add(view.top) >= count))),
        }
    }

    #[test]
    fn a_page_is_the_whole_rows_of_the_height(top in any::<u32>(), height in any::<u32>(), head in 0u32..40) {
        let view = View::of(top, Height(height), RowHeight::DEFAULT, Header(head));
        prop_assert_eq!(view.top, top);
        prop_assert_eq!(view.page, height.saturating_sub(head).wrapping_div(16));
    }

    #[test]
    fn a_row_is_placed_from_the_top_row(view in view(), item in 0u32..80, widths in proptest::collection::vec(0u32..1000, 0..5)) {
        let columns: Vec<Width> = widths.iter().copied().map(Width).collect();
        let [left, top, right, bottom] = view.bounds(item, &columns);
        prop_assert_eq!((left, right), (0, widths.iter().sum::<u32>()));
        // 上へ出た行の上端は、2 の補数の負の数。
        let expected = i64::from(item).saturating_sub(i64::from(view.top)).saturating_mul(i64::from(view.row)).saturating_add(i64::from(view.head));
        prop_assert_eq!(i64::from(top.cast_signed()), expected);
        prop_assert_eq!(bottom, top.wrapping_add(view.row));
    }

    #[test]
    fn showing_an_item_moves_the_least(view in view(), item in 0u32..80) {
        let top = view.shown(item);
        let visible = |top: u32| item >= top && item < top.saturating_add(view.page);
        if visible(view.top) {
            prop_assert_eq!(top, view.top);
        } else if view.page > 0 {
            prop_assert!(visible(top));
            let nearer = if top > view.top { top.saturating_sub(1) } else { top.saturating_add(1) };
            prop_assert!(!visible(nearer) || nearer == view.top);
        } else {
            prop_assert_eq!(top, if item < view.top { item } else { item.saturating_add(1) });
        }
    }

    #[test]
    fn paging_goes_to_the_edge_of_the_page_first(view in view(), focus in proptest::option::of(0u32..80)) {
        let (up, down) = (view.page_up(focus), view.page_down(focus));
        let stride = view.page.saturating_sub(1).max(1);
        if let Some(at) = focus {
            prop_assert_eq!(up, if at > view.top { view.top } else { at.saturating_sub(stride) });
            match view.top.saturating_add(view.page).checked_sub(1) {
                Some(last) if at < last => prop_assert_eq!(down, last),
                Some(_) | None => prop_assert_eq!(down, at.saturating_add(stride)),
            }
            prop_assert!(up <= at && down >= at);
        } else {
            prop_assert_eq!(up, 0);
            prop_assert!(down <= view.top.saturating_add(view.page));
        }
    }
}
