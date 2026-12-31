//! ウィザードの置き場とボタンの状態の性質。

use proptest::prelude::*;

use super::*;

proptest! {
    #[test]
    fn the_buttons_keep_their_order(width in 0..2000i32, height in 0..2000i32, help: bool) {
        let found = layout(Extent { width, height }, help);
        let [back, next, cancel, help_at] = found.buttons_x;
        prop_assert!(back < next && next < cancel && cancel < help_at);
        prop_assert!(found.page.size.width >= SMALLEST_PAGE.width && found.page.size.height >= SMALLEST_PAGE.height);
        let shown = if help { help_at } else { cancel };
        prop_assert!(shown.saturating_add(BUTTON.width) <= found.client.width);
    }

    #[test]
    fn the_page_is_placed_last(width in 0..2000i32, help: bool) {
        let found = layout(Extent { width, height: 100 }, help);
        let all = moves(&found, Extent { width: 500, height: 300 }, help);
        prop_assert_eq!(all.last().copied(), Some(Move { target: Target::Page, act: Act::Raise(found.page) }));
    }

    #[test]
    fn the_chosen_button_is_enabled(flags in 0..16u32) {
        let found = buttons(flags).map(|state| (state.chosen, state.enabled, state.finish, state.finishing));
        let usable = found.is_some_and(|(chosen, [back, next], finish, finishing)| match chosen {
            BACK_ID => back,
            NEXT_ID => next && !finishing,
            FINISH_ID => finish == Some(true) && finishing,
            _ => true,
        });
        prop_assert!(usable);
    }

    #[test]
    fn other_flags_are_refused(flags in 16..u32::MAX) {
        prop_assert!(buttons(flags).is_none());
    }
}
