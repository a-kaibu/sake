//! 部品の木と窓。

use proptest::prelude::*;

use super::{Child, Kind, Opening, Screen};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_view_moves_to_its_new_parent(moves in prop::collection::vec((0_u64..5, 0_u64..5), 0..20)) {
        let mut screen = Screen::default();
        for at in 0..5 {
            screen.place(at, Kind::View);
        }
        for (parent, child) in moves {
            if screen.add(Child { parent, child }) {
                prop_assert_eq!(screen.views.get(&parent).unwrap().subviews.last(), Some(&child));
                prop_assert_eq!(screen.views.get(&child).unwrap().parent, Some(parent));
            }
            let itself = screen.add(Child { parent, child: parent });
            prop_assert!(!itself);
        }
        for (at, view) in &screen.views {
            let holders: Vec<u64> = screen.views.iter().filter(|(_, holder)| holder.subviews.contains(at)).map(|(holder, _)| *holder).collect();
            prop_assert_eq!(holders, view.parent.into_iter().collect::<Vec<_>>());
        }
    }

    #[test]
    fn only_the_last_window_closing_counts(shown in prop::collection::vec(any::<bool>(), 1..5), closed in 0_usize..5) {
        let mut screen = Screen::default();
        for (at, visible) in (0_u64..).zip(&shown) {
            screen.open(Opening { window: at, content: at.wrapping_add(100) });
            let window = screen.windows.get(&at).unwrap();
            prop_assert_eq!((&window.title, window.visible), (&Vec::new(), false));
            screen.windows.get_mut(&at).unwrap().visible = *visible;
        }
        let was = shown.get(closed) == Some(&true);
        let others = (0_usize..).zip(&shown).any(|(at, visible)| at != closed && *visible);
        prop_assert_eq!(screen.close(sake_num::len64(closed)), was && !others);
    }
}
