//! タブ。

use proptest::prelude::*;

use super::Placing;
use crate::appkit::views::{Kind, Screen};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn only_the_selected_page_is_in_the_window(places in prop::collection::vec(0_usize..4, 1..5), chosen in 0_usize..6) {
        let mut screen = Screen::default();
        screen.place(1, Kind::Tabs { items: Vec::new(), selected: None, position: 1 });
        let mut order: Vec<u64> = Vec::new();
        for (at, place) in (10_u64..).zip(places) {
            let page = at.saturating_add(100);
            screen.place(page, Kind::View);
            screen.tab_item(at).view = page;
            let index = place.min(order.len());
            let beyond = screen.insert_tab(1, Placing { item: at, index: order.len().saturating_add(1) });
            let added = screen.insert_tab(1, Placing { item: at, index });
            let again = screen.insert_tab(1, Placing { item: at, index });
            prop_assert!(!beyond && added && !again);
            order.insert(index, at);
        }
        let first = screen.tabs(1).map(|(items, selected)| (items.to_vec(), selected));
        prop_assert_eq!(first, Some((order.clone(), Some(10))));
        let serial = screen.tab_item(10).serial;
        prop_assert_eq!(screen.tab_item(10).serial, serial);
        let done = screen.select_tab(1, chosen);
        prop_assert_eq!(done, chosen < order.len());
        let selected = order.get(chosen).copied().unwrap_or(10);
        prop_assert_eq!(screen.tabs(1).and_then(|(_, selected)| selected), Some(selected));
        let page = screen.tab_item(selected).view;
        prop_assert_eq!(screen.views.get(&1).map(|view| view.subviews.clone()), Some(vec![page]));
    }
}
