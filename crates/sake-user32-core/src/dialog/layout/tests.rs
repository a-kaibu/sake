use proptest::prelude::*;
use sake_geom::{Point, Rect};

use super::{Item, combo_edit, laid, Lines, whole_lines};
use crate::control::kind::Kind;
use crate::control::{Plan, SystemClass};
use crate::control::list::List;
use crate::template::Styles;

fn item(kind: Kind, pixels: [i32; 4], down: i32, icon: u32) -> Item {
    Item { plan: Plan { class: SystemClass::Static, style: 0x5000_0000, ex_style: 0, kind }, pixels, down, origin: Point { x: 100, y: 200 }, icon }
}

proptest! {
    #[test]
    fn a_combo_box_is_closed_by_the_unit(height in 0i32..500, down in 1i32..100) {
        let out = laid(item(Kind::ComboBox { list: Box::new(List::default()), dropped: 0 }, [1, 2, 50, height], down, 0));
        prop_assert_eq!(out.window.top, 202);
        prop_assert_eq!(out.window.bottom, 202i32.saturating_add(down).saturating_add(8));
        let dropped = if let Kind::ComboBox { dropped, .. } = out.kind { Some(dropped) } else { None };
        prop_assert_eq!(dropped, Some(height));
    }

    #[test]
    fn an_icon_takes_its_own_size(icon in 1u32..100) {
        let out = laid(item(Kind::IconStatic { icon: 0 }, [0, 0, 5, 5], 16, icon));
        prop_assert_eq!((out.window.right, out.window.bottom), (132, 232));
        let bare = laid(item(Kind::IconStatic { icon: 0 }, [0, 0, 5, 5], 16, 0));
        prop_assert_eq!((bare.window.right, bare.window.bottom), (105, 205));
    }

    #[test]
    fn a_combo_edit_leaves_room_for_the_button(width in 30i32..500, height in 10i32..100) {
        let window = Rect { left: 0, top: 0, right: width, bottom: height };
        let edit = combo_edit(Styles { style: 0, ex_style: 0 }, window);
        prop_assert_eq!(edit.at, Rect { left: 3, top: 3, right: width.saturating_sub(20), bottom: height.saturating_sub(3) });
    }

    #[test]
    fn a_list_box_holds_whole_lines(height in 0i32..600, edges in 0i32..8, line in 1i32..40) {
        let out = whole_lines(height, Lines { edges, line });
        let inside = out.saturating_sub(edges);
        prop_assert!(out <= height);
        prop_assert!(height.saturating_sub(out) < line);
        if height.saturating_sub(edges) >= line {
            prop_assert_eq!(inside.checked_rem(line), Some(0));
        } else {
            prop_assert_eq!(out, height);
        }
    }
}
