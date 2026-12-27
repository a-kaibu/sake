use proptest::prelude::*;

use super::{Combo, Kind, Offered, Refused, Screen};
use crate::appkit::views::Wiring;

/// 欄の番地。
const AT: u64 = 0x100;

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    #[test]
    fn choosing_puts_the_item_in_the_field(texts in prop::collection::vec("[a-z]{1,4}", 1..5), pick in any::<prop::sample::Index>()) {
        let mut screen = Screen::default();
        screen.place(AT, Kind::Combo { list: Combo::default(), wiring: Wiring::default() });
        for text in &texts {
            let added = screen.add_item(AT, Offered { object: 0, text: units(text) });
            prop_assert!(added);
        }
        prop_assert_eq!(screen.combo(AT).map(|list| list.selected), Some(None));
        let index = pick.index(texts.len());
        let serial = screen.views.get(&AT).map_or(0, |view| view.serial);
        let chosen = screen.combo(AT).and_then(|list| list.items.get(index)).map_or(0, |item| item.serial);
        prop_assert_eq!(screen.press(chosen), Err(Refused::NotPressable));
        prop_assert!(screen.press(serial).is_ok());
        prop_assert_eq!(screen.press(serial), Err(Refused::ListOpen));
        prop_assert!(screen.press(chosen).is_ok());
        let list = screen.combo(AT).cloned().unwrap_or_default();
        prop_assert_eq!(list.value, units(&texts[index]));
        prop_assert_eq!((list.selected, list.open), (Some(index), false));
        prop_assert!(!screen.choose_item(AT, texts.len()));
    }
}
