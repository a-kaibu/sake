use proptest::prelude::*;
use sake_geom::Size;
use sake_raster::gdi::region::Area;

use super::{Cell, Ensuring, Redraw, ListView, Painting, Resumed, Stale, Waiting, changed, deferred, repaints, resumed};
use crate::listview::face::keeps_picture;
use crate::listview::rows::{Column, Row};

/// 高さ 17 の行の一覧。
fn list(items: u32) -> ListView {
    let column = Column { text: Vec::new(), width: 100, format: 0, subitem: 0 };
    let rows = (0..items).map(|_| Row { cells: Vec::new(), state: 0, param: 0, image: 0 }).collect();
    ListView { columns: vec![column.clone(), column], rows, header: 17, line: 17, top: Some(0), ..ListView::default() }
}

proptest! {
    #[test]
    fn a_repainted_message_is_not_one_that_keeps_the_picture(message in 0_u32..0x2000) {
        let both = repaints(message) && keeps_picture(message);
        prop_assert!(!both);
    }

    #[test]
    fn a_deferred_message_is_not_taken_otherwise(message in 0_u32..0x2000) {
        let both = deferred(message) && (repaints(message) || keeps_picture(message));
        prop_assert!(!both);
    }

    #[test]
    fn resuming_paints_only_changed_rows(rows in prop::collection::vec(0_u32..5, 0..4), from in any::<bool>()) {
        let mut stale: Vec<Stale> = rows.iter().map(|&row| Stale::Row(row)).collect();
        if from {
            stale.push(Stale::All);
        }
        let nothing = Resumed { stale: Vec::new(), paint: false };
        prop_assert_eq!(resumed(stale.clone(), Waiting::Whole), Ok(nothing.clone()));
        let idle = resumed(stale.clone(), Waiting::Nothing);
        if stale.is_empty() {
            prop_assert_eq!(idle, Ok(nothing));
        } else if from {
            prop_assert!(idle.is_err());
        } else {
            prop_assert_eq!(idle, Ok(Resumed { stale: stale.clone(), paint: true }));
        }
        prop_assert_eq!(resumed(stale.clone(), Waiting::Part).is_err(), !stale.is_empty());
    }

    #[test]
    fn only_the_changed_rows_are_stale(before in prop::collection::vec(0_u32..4, 0..6), after in prop::collection::vec(0_u32..4, 0..6)) {
        let stale = changed(&before, &after);
        if after.len() >= before.len() {
            for (item, (was, is)) in (0_u32..).zip(before.iter().zip(&after)) {
                prop_assert_eq!(stale.contains(&Stale::Row(item)), was != is);
            }
        } else if after.is_empty() {
            prop_assert_eq!(stale, vec![Stale::All]);
        } else {
            prop_assert_eq!(stale, vec![Stale::From(u32::try_from(after.len()).unwrap())]);
        }
    }

    #[test]
    fn a_stale_area_stays_inside_the_client(width in 0_u32..400, height in 0_u32..200, item in 0_u32..12, column in 0_u32..3) {
        let list = list(10);
        for stale in [Stale::All, Stale::Row(item), Stale::From(item), Stale::Cell(Cell { item, column })] {
            if let Some(area) = list.stale_area(Size { width, height }, stale) {
                let inside = area.left >= 0 && area.left < area.right && area.right <= i64::from(width);
                let upright = area.top >= 0 && area.top < area.bottom && area.bottom <= i64::from(height);
                prop_assert!(inside && upright);
            }
        }
    }

    #[test]
    fn only_the_rows_in_the_update_are_repainted(top in 0_i64..120, height in 1_i64..60) {
        let list = list(5);
        let painting = Painting { height: 200, focused: true, keeps_selection: false };
        let cells: Vec<Cell> = (0..5).map(|item| Cell { item, column: 0 }).collect();
        let update = [Area { left: 0, top, right: 10, bottom: top.saturating_add(height) }];
        let kept = list.repainted(cells.clone(), painting, &update);
        for cell in cells {
            let row = i64::from(list.view(200).row_top(cell.item));
            prop_assert_eq!(kept.contains(&cell), top < row.saturating_add(17) && top.saturating_add(height) > row);
        }
    }

    #[test]
    fn a_shown_list_never_scrolls(top in 0_u32..8, item in 0_u32..12, height in 20_u32..200, visible: bool, drawing: bool) {
        let mut list = list(10);
        list.top = Some(top);
        if !drawing {
            list.redraw = Redraw::Off(Vec::new());
        }
        let view = list.view(height);
        let got = list.ensure(Ensuring { item, height, visible });
        let moves = view.shown(item) != view.top;
        if item >= 10 {
            prop_assert_eq!(got, Ok(false));
            prop_assert_eq!(list.top, Some(top));
        } else if visible && drawing && moves {
            prop_assert!(got.is_err());
            prop_assert_eq!(list.top, Some(top));
        } else {
            prop_assert_eq!(got, Ok(true));
            prop_assert_eq!(list.top, Some(view.shown(item)));
        }
    }
}
