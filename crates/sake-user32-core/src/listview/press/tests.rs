use proptest::prelude::*;

use super::{Spot, clicked, List, Notices, Pushed, drag_code, notices, pressable, pushed};
use sake_geom::Point;

use crate::cases::User32Case;
use crate::listview::act::{Act, Mouse, Press, Todo};
use crate::listview::keys::Held;
use crate::listview::rows::Row;
use crate::listview::state::ListView;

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

    #[test]
    fn a_click_on_nothing_waits_or_tells(right: bool, double: bool, count in 0usize..4, focused: bool) {
        let mut list = ListView { rows: Row::blank(count), top: Some(0), line: 17, header: 0, ..ListView::default() };
        let spot = Spot { item: None, focused, height: 200, corner: Point { x: 10, y: 20 } };
        let mouse = Mouse { x: 1, y: 1, right, double, held: Held { shift: false, control: false } };
        match clicked(&mut list, spot, mouse) {
            Ok(todos) => {
                if let Some(pressing) = list.pressing {
                    prop_assert_eq!((pressing.x, pressing.y, pressing.right), (11, 21, right));
                    prop_assert!(matches!(todos.last(), Some(Todo::Then(Act::Press(Press::Capture)))));
                }
            }
            Err(case) => prop_assert_eq!(case, User32Case::ListItemForm),
        }
    }
}

