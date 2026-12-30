use proptest::prelude::*;

use super::{List, Notices, Pushed, drag_code, notices, pressable, pushed};
use crate::cases::User32Case;

proptest! {
    #[test]
    fn the_message_names_the_button_and_the_count(message in 0x0200u32..0x0210) {
        let found = pushed(message);
        prop_assert_eq!(found.right, message == 0x0204 || message == 0x0206);
        prop_assert_eq!(found.double, message == 0x0203 || message == 0x0206);
    }

    #[test]
    fn only_an_idle_list_without_label_edit_takes_a_press(edit_labels in any::<bool>(), waiting in any::<bool>()) {
        let expected = match (edit_labels, waiting) {
            (true, _) => Err(User32Case::UnmeasuredControlStyle),
            (false, true) => Err(User32Case::UnmeasuredControlMessage),
            (false, false) => Ok(()),
        };
        prop_assert_eq!(pressable(List { edit_labels, waiting }), expected);
    }

    #[test]
    fn a_click_tells_its_own_code(right in any::<bool>(), double in any::<bool>(), on_item in any::<bool>()) {
        let Notices { click, menu, activate } = notices(Pushed { right, double }, on_item);
        let codes = [[0xFFFF_FFFEu32, 0xFFFF_FFFD], [0xFFFF_FFFB, 0xFFFF_FFFA]];
        prop_assert_eq!(Some(click), codes.get(usize::from(right)).and_then(|row| row.get(usize::from(double))).copied());
        prop_assert_eq!(menu, right && !double);
        prop_assert_eq!(activate, double && !right && on_item);
        prop_assert_eq!(drag_code(right), if right { 0xFFFF_FF91 } else { 0xFFFF_FF93 });
    }
}
