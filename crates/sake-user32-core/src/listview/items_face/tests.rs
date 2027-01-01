use proptest::prelude::*;

use sake_geom::{Point, Size};

use super::{Cell, Place, cell_ops, cells, image_at};
use crate::cases::User32Case;
use crate::listview::rows::{Column, Row};
use crate::listview::state::ListView;
use crate::look::Draw;

fn list(rows: usize, columns: u32) -> ListView {
    let columns = (0..columns).map(|_| Column { text: Vec::new(), width: 50, format: 0 }).collect();
    ListView { rows: Row::blank(rows), columns, line: 14, header: 17, spaced: true, ..ListView::default() }
}

proptest! {
    #[test]
    fn the_cells_of_the_visible_rows(rows in 0_usize..20, columns in 1_u32..4, height in 0_u32..200) {
        let list = list(rows, columns);
        let got = cells(&list, height).unwrap();
        let shown = (0..u32::try_from(rows).unwrap()).filter(|item| list.view(height).row_top(*item) < height).count();
        prop_assert_eq!(got.len(), shown.saturating_mul(usize::try_from(columns).unwrap()));
        for Cell { item, column } in got {
            let place = list.place(Cell { item, column }, height).unwrap();
            let below = item.saturating_mul(14).saturating_add(19);
            prop_assert_eq!(place.top, i64::from(below));
            prop_assert_eq!(list.view(height).row_top(item), below);
            prop_assert_eq!(place.left, i64::from(column.saturating_mul(50)));
        }
    }

    #[test]
    fn a_text_stays_inside_its_column(width in 0_u32..200, extent in 0_u32..200, first: bool, right: bool) {
        let format = u32::from(right && !first);
        let icon = Size { width: if first { 16 } else { 0 }, height: 16 };
        let place = Place { left: 100, width, top: 19, first, format, row: 17, icon };
        let start: i64 = if first { 20 } else { 6 };
        match cell_ops::<()>(place, b"a".to_vec(), Size { width: extent, height: 13 }) {
            Ok(draws) => {
                let [Draw::Text(at, ..)] = draws.as_slice() else { return Err(TestCaseError::fail("one text")) };
                prop_assert!(at.x >= start.saturating_add(100));
                prop_assert!(at.x.saturating_add(i64::from(extent)) <= i64::from(width).saturating_add(94));
                prop_assert_eq!(at.y, 21);
            }
            Err(case) => {
                prop_assert_eq!(case, User32Case::VisibleControlRepaint);
                prop_assert!(i64::from(extent) > i64::from(width).saturating_sub(start).saturating_sub(6));
            }
        }
    }
}

proptest! {
    #[test]
    fn an_image_sits_at_the_left_of_the_first_column(left in 0_i64..300, row in 16_u32..40, width in 0_u32..20) {
        let icon = Size { width, height: 16 };
        let place = Place { left, width: 100, top: 19, first: true, format: 0, row, icon };
        let below = i64::from(row.saturating_sub(16) / 2).saturating_add(19);
        prop_assert_eq!(image_at(place), (width != 0).then(|| Point { x: left.saturating_add(2), y: below }));
    }
}

#[test]
fn only_plain_rows_are_painted() {
    assert!(cells(&list(2, 1), 96).is_ok());
    let mut selected = list(2, 1);
    selected.rows[1].state = 2;
    assert_eq!(cells(&selected, 96), Err(User32Case::VisibleControlRepaint));
}
