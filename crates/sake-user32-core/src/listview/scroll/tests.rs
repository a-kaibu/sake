use proptest::prelude::*;

use super::*;

fn view() -> impl Strategy<Value = View> {
    (0u32..50, 0u32..12).prop_map(|(top, page)| View { top, page })
}

proptest! {
    #[test]
    fn a_page_is_the_whole_rows_of_the_height(top in any::<u32>(), height in any::<u32>()) {
        let view = View::of(top, Height(height));
        prop_assert_eq!(view.top, top);
        prop_assert_eq!(view.page, height.wrapping_div(16));
    }

    #[test]
    fn a_row_is_placed_from_the_top_row(view in view(), item in 0u32..80, widths in proptest::collection::vec(0u32..1000, 0..5)) {
        let columns: Vec<Width> = widths.iter().copied().map(Width).collect();
        let [left, top, right, bottom] = view.bounds(item, &columns);
        prop_assert_eq!((left, right), (0, widths.iter().sum::<u32>()));
        // 上へ出た行の上端は、2 の補数の負の数。
        let expected = i64::from(item).saturating_sub(i64::from(view.top)).saturating_mul(16);
        prop_assert_eq!(i64::from(top.cast_signed()), expected);
        prop_assert_eq!(bottom, top.wrapping_add(16));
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
