//! メニューを押す性質の試験。

use proptest::prelude::*;

use super::{Pressed, Refused, Screen};
use crate::appkit::menus::{Menu, Place};
use crate::appkit::views::Opening;

/// 行の項目の下に、区切りを挟んで `count` 個の項目を持つ画面。項目の番地は 100 から、区切りは 50。
fn screen(count: u64) -> Screen {
    let mut screen = Screen::default();
    screen.menus.main = 1;
    for menu in [1, 2] {
        screen.menus.menus.insert(menu, Menu::default());
    }
    screen.place_item(10, false);
    if let Some(item) = screen.menus.items.get_mut(&10) {
        item.submenu = Some(2);
    }
    screen.menus.add(Place { menu: 1, item: 10 });
    screen.place_item(50, true);
    screen.menus.add(Place { menu: 2, item: 50 });
    for number in 0..count {
        let at = 100_u64.saturating_add(number);
        screen.place_item(at, false);
        if let Some(item) = screen.menus.items.get_mut(&at) {
            item.action = 7;
        }
        screen.menus.add(Place { menu: 2, item: at });
    }
    screen
}

proptest! {
    /// 開いた一覧の番号の項目は、区切りを数えずに選ばれ、その動作を送って一覧は閉じる。
    #[test]
    fn a_chosen_item_sends_and_closes(count in 1_u64..8, pick in 0_u32..10) {
        let mut screen = screen(count);
        let early = screen.choose_menu(pick);
        prop_assert_eq!(early, Err(Refused::NotPressable));
        let bar = screen.menus.items.get(&10).map(|item| item.serial).ok_or_else(|| TestCaseError::fail("bar"))?;
        prop_assert_eq!(screen.press(bar), Ok(Pressed::Nothing));
        let chosen = screen.choose_menu(pick);
        if u64::from(pick) < count {
            let sender = 100_u64.saturating_add(u64::from(pick));
            let sent = matches!(chosen, Ok(Pressed::Chain { sender: from, .. }) if from == sender);
            prop_assert!(sent && screen.menus.open.is_empty());
        } else {
            prop_assert_eq!(chosen, Err(Refused::NotPressable));
        }
    }

    /// キーウィンドウは、出ている窓のうち最後に前に出したもの。
    #[test]
    fn the_front_window_is_the_last_raised(order in proptest::collection::vec(0_u64..3, 1..6)) {
        let mut screen = Screen::default();
        prop_assert_eq!(screen.front(), None);
        for window in 0..3_u64 {
            screen.open(Opening { window, content: window.saturating_add(10), style: 1 });
        }
        for window in &order {
            screen.show(*window);
        }
        prop_assert_eq!(screen.front(), order.last().map(|window| window.saturating_add(10)));
    }
}
