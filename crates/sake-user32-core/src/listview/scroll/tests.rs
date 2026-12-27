use proptest::prelude::*;

use super::*;

fn view() -> impl Strategy<Value = View> {
    (0u32..50, 0u32..12).prop_map(|(top, page)| View { top, page })
}

proptest! {
    #[test]
    fn a_page_is_the_whole_rows_of_the_height(top in any::<u32>(), height in any::<u32>()) {
        let view = View::of(top, height);
        prop_assert_eq!(view.top, top);
        prop_assert!(u64::from(view.page) * 16 <= u64::from(height));
        prop_assert!((u64::from(view.page) + 1) * 16 > u64::from(height));
    }

    #[test]
    fn a_row_is_placed_from_the_top_row(view in view(), item in 0u32..80, width in any::<u32>()) {
        let [left, top, right, bottom] = view.bounds(item, width);
        prop_assert_eq!((left, right), (0, width));
        prop_assert_eq!(top as i32, (item as i32 - view.top as i32) * 16);
        prop_assert_eq!(bottom as i32, top as i32 + 16);
    }

    #[test]
    fn showing_an_item_moves_the_least(view in view(), item in 0u32..80) {
        let top = view.shown(item);
        let visible = |top: u32| item >= top && item < top + view.page;
        if visible(view.top) {
            prop_assert_eq!(top, view.top);
        } else if view.page > 0 {
            prop_assert!(visible(top));
            let nearer = if top > view.top { top - 1 } else { top + 1 };
            prop_assert!(!visible(nearer) || nearer == view.top);
        } else {
            prop_assert_eq!(top, if item < view.top { item } else { item + 1 });
        }
    }

    #[test]
    fn paging_goes_to_the_edge_of_the_page_first(view in view(), focus in proptest::option::of(0u32..80)) {
        let (up, down) = (view.page_up(focus), view.page_down(focus));
        let stride = view.page.saturating_sub(1).max(1);
        match focus {
            Some(at) => {
                prop_assert_eq!(up, if at > view.top { view.top } else { at.saturating_sub(stride) });
                let last = (view.top + view.page).checked_sub(1);
                prop_assert_eq!(down, last.filter(|&last| at < last).unwrap_or(at + stride));
                prop_assert!(up <= at && down >= at);
            }
            None => {
                prop_assert_eq!(up, 0);
                prop_assert!(down <= view.top + view.page);
            }
        }
    }
}
