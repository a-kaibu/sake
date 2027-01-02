use proptest::prelude::{any, prop, prop_assert, prop_assert_eq, proptest};

use super::{Removal, Wanted, remove, report};
use crate::cases::User32Case;
use crate::listview::order::{Added, Order};
use crate::listview::rows::{Column, Row};

fn listed(count: u32) -> (Vec<Column>, Order) {
    let mut order = Order::default();
    let mut columns = Vec::new();
    for column in 0..count {
        order.add(Added { column, position: None });
        columns.push(Column { text: vec![65], width: column.saturating_add(10), format: 1, subitem: column });
    }
    (columns, order)
}

proptest! {
    #[test]
    fn only_the_asked_fields_are_reported(count in 0u32..4, index in any::<u32>(), near in 0u32..5, mask in 0u32..0x80, far: bool) {
        let (columns, order) = listed(count);
        let index = if far { index } else { near };
        let got = report(Wanted { columns: &columns, order: &order, index, mask });
        if index >= count {
            prop_assert_eq!(got, Ok(None));
        } else if mask >= 0x40 {
            prop_assert_eq!(got, Err(User32Case::ListItemForm));
        } else {
            let got = got.unwrap().unwrap();
            prop_assert_eq!(got.format, (mask & 1 != 0).then_some(0x4001));
            prop_assert_eq!(got.width, (mask & 2 != 0).then_some(index.saturating_add(10)));
            prop_assert_eq!(got.text.is_some(), mask & 4 != 0);
            prop_assert_eq!(got.subitem, (mask & 8 != 0).then_some(index));
            prop_assert_eq!(got.image, (mask & 16 != 0).then_some(0));
            prop_assert_eq!(got.order, (mask & 32 != 0).then_some(index));
        }
    }

    #[test]
    fn removing_a_column_closes_the_gap(count in 0u32..5, index in 0u32..6, held in prop::collection::vec(prop::option::of(0u16..9), 0..6)) {
        let (mut columns, mut order) = listed(count);
        let mut rows = Row::blank(1);
        for (subitem, unit) in held.iter().enumerate() {
            rows[0].set_cell(u32::try_from(subitem).unwrap(), unit.map(|unit| vec![unit]));
        }
        let before = rows[0].clone();
        let removed = remove(Removal { columns: &mut columns, order: &mut order, rows: &mut rows }, index);
        prop_assert_eq!(removed, index < count);
        let left = if removed { count.saturating_sub(1) } else { count };
        let widths: Vec<u32> = columns.iter().map(|column| column.width).collect();
        prop_assert_eq!(widths, (0..count).filter(|&one| !removed || one != index).map(|one| one.saturating_add(10)).collect::<Vec<_>>());
        prop_assert_eq!(order.columns(), (0..left).collect::<Vec<_>>());
        for subitem in 0..6u32 {
            let from = if removed && index != 0 && subitem >= index { subitem.saturating_add(1) } else { subitem };
            prop_assert!(rows[0].cell(subitem) == before.cell(from));
        }
    }
}

proptest! {
    #[test]
    fn a_removed_cell_pulls_the_later_ones_down(held in prop::collection::vec(prop::option::of(0u16..9), 0..5), removed in 0u32..6) {
        let mut row = Row::blank(1).remove(0);
        for (subitem, unit) in held.iter().enumerate() {
            row.set_cell(u32::try_from(subitem).unwrap(), unit.map(|unit| vec![unit]));
        }
        let before = row.clone();
        row.remove_cell(removed);
        for subitem in 0..6u32 {
            let from = if subitem >= removed { subitem.saturating_add(1) } else { subitem };
            prop_assert!(row.cell(subitem) == before.cell(from));
        }
    }
}
