use proptest::prelude::*;
use sake_geom::{Point, Rect};

use super::{Opened, spot};
use crate::popup::{Gutter, Layout, Row, layout};
use crate::track::{Slot, Spot};

fn any_layout() -> impl Strategy<Value = Layout> {
    let row = prop_oneof![Just(Row::Separator), (0i32..200).prop_map(|name| Row::Entry { name, accelerator: None })];
    proptest::collection::vec(row, 1..8).prop_map(|rows| layout(&rows, Gutter::Plain).unwrap())
}

fn any_point() -> impl Strategy<Value = Point<i32>> {
    (-20i32..400, -20i32..400).prop_map(|(x, y)| Point { x, y })
}

const BAR: [(Slot, Rect<i32>); 2] = [(Slot::Item(0), Rect { left: 0, top: 0, right: 40, bottom: 19 }), (Slot::Item(1), Rect { left: 40, top: 0, right: 90, bottom: 19 })];

proptest! {
    /// 項目の答えは、その深さのその項目の長方形が点を含むときだけで、より深いメニューのウィンドウは点を含まない。
    /// 行と外の答えは、どのメニューのウィンドウも点を含まないときだけである。
    #[test]
    fn the_answer_is_the_frontmost_thing_under_the_point(
        menus in proptest::collection::vec((any_point(), any_layout()), 0..4),
        at in any_point(),
    ) {
        let opened: Vec<_> = menus.iter().map(|(origin, layout)| Opened { origin: *origin, layout }).collect();
        let window = |menu: &Opened<'_>| Rect {
            left: menu.origin.x,
            top: menu.origin.y,
            right: menu.origin.x.saturating_add(menu.layout.size.width),
            bottom: menu.origin.y.saturating_add(menu.layout.size.height),
        };
        let covering = opened.iter().rposition(|menu| window(menu).contains(at));
        match spot(at, &opened, &BAR) {
            Spot::Entry { depth, item } => {
                prop_assert_eq!(covering, Some(depth));
                let menu = opened[depth];
                let row = menu.layout.rows[usize::try_from(item).unwrap()];
                let within = Point { x: at.x.saturating_sub(menu.origin.x), y: at.y.saturating_sub(menu.origin.y) };
                prop_assert!(row.contains(within));
            }
            Spot::Border => prop_assert!(covering.is_some()),
            Spot::Bar(slot) => {
                prop_assert_eq!(covering, None);
                prop_assert!(BAR.iter().any(|(of, rect)| *of == slot && rect.contains(at)));
            }
            Spot::Outside => {
                prop_assert_eq!(covering, None);
                prop_assert!(BAR.iter().all(|(_, rect)| !rect.contains(at)));
            }
        }
    }
}
