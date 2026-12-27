//! メニューの状態の性質の試験。

use proptest::prelude::*;

use super::{Item, Menu, Menus, Place};

proptest! {
    /// 項目は一つのメニューに一度だけ入り、区切りと、下の一覧も動作も無い項目は有効にならない。
    #[test]
    fn an_item_sits_in_one_menu(menu in 1_u64..100, item in 100_u64..200, serial: u32, answered: bool, action: u64) {
        let mut menus = Menus::default();
        menus.menus.insert(menu, Menu::default());
        menus.items.insert(item, Item::new(serial));
        let first = menus.add(Place { menu, item });
        let again = menus.add(Place { menu, item });
        prop_assert!(first && !again);
        prop_assert_eq!(menus.find(serial), Some(item));
        let held = Item { action, ..Item::new(serial) };
        prop_assert_eq!(held.validated(answered), action != 0 && answered);
        prop_assert!(!Item::separator(serial).validated(answered));
    }

    /// 開いた一覧があれば、その項目と行の項目だけが押せる。行の項目を開くと、開いていた一覧は閉じる。
    #[test]
    fn only_shown_items_are_reachable(serial: u32) {
        let mut menus = Menus { main: 1, ..Menus::default() };
        for (menu, item, submenu) in [(1, 10, Some(2)), (2, 20, Some(3)), (3, 30, None)] {
            menus.menus.insert(menu, Menu::default());
            menus.items.insert(item, Item { submenu, ..Item::new(serial) });
            let added = menus.add(Place { menu, item });
            prop_assert!(added);
        }
        prop_assert!(menus.reachable(10) && !menus.reachable(20));
        menus.expand(10);
        prop_assert!(menus.reachable(20) && !menus.reachable(30));
        menus.expand(20);
        prop_assert!(menus.reachable(30) && menus.reachable(10) && !menus.reachable(20));
        menus.expand(10);
        prop_assert_eq!(&menus.open, &vec![2]);
    }
}
