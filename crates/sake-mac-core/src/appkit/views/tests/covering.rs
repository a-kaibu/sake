//! 窓の中身の入れ替えと、キーウィンドウになれない窓。

use proptest::prelude::*;

use super::{Caret, Child, Ink, Kind, Opening, Screen, Style};
use crate::appkit::views::Content;

/// 打てる欄を一つ持つ中身の窓。番地は窓が 1、中身が 2、欄が 3。
fn with_field(style: u64) -> Screen {
    let mut screen = Screen::default();
    screen.open(Opening { window: 1, content: 2, style });
    screen.place(3, Kind::Field { value: Vec::new(), caret: Caret::End, style: Style::FIELD, ink: Ink::default() });
    assert!(screen.add(Child { parent: 2, child: 3 }));
    screen
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_borderless_window_does_not_take_the_keys(style in 0_u64..16) {
        let mut screen = with_field(style);
        screen.order_front(1);
        // (題の帯 1 か、大きさを変える縁 8)
        let keyable = style & 9 != 0;
        prop_assert_eq!(screen.focus, keyable.then_some(3));
        prop_assert_eq!(screen.front(), keyable.then_some(2));
        prop_assert!(screen.windows.get(&1).is_some_and(|window| window.visible));
    }

    #[test]
    fn a_content_view_replaces_the_old_one(levels in proptest::collection::vec(-2_i64..3, 2..6)) {
        let mut screen = with_field(1);
        screen.order_front(1);
        screen.place(4, Kind::View);
        screen.open(Opening { window: 5, content: 6, style: 0 });
        // (ほかの窓の中身、上の部品のある部品、部品でないものは入れられない)
        prop_assert_eq!(screen.set_content(Content { window: 1, view: 6 }), None);
        prop_assert_eq!(screen.set_content(Content { window: 1, view: 3 }), None);
        prop_assert_eq!(screen.set_content(Content { window: 1, view: 9 }), None);
        prop_assert_eq!(screen.set_content(Content { window: 1, view: 4 }), Some(2));
        prop_assert_eq!(screen.focus, None);
        prop_assert_eq!(screen.windows.get(&1).map(|window| window.content), Some(4));
        // (出した順より高さが先)
        let mut shown = Vec::new();
        for (window, &level) in (10_u64..).zip(&levels) {
            screen.open(Opening { window, content: window.wrapping_add(100), style: 1 });
            screen.windows.get_mut(&window).unwrap().level = level;
            screen.show(window);
            shown.push((level, window.wrapping_add(100)));
        }
        screen.close(1);
        let front = shown.iter().enumerate().max_by_key(|(order, (level, _))| (*level, *order)).map(|(_, (_, content))| *content);
        prop_assert_eq!(screen.front(), front);
    }
}
