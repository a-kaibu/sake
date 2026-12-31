use proptest::prelude::*;

use super::{Kind, Shape, Sort, convert, packed, unpacked};
use crate::effect::{Parameter, Table};

fn matrix(rows: u32, columns: u32, elements: u32) -> Parameter {
    let count = elements.max(1);
    Parameter { class: 2, kind: 3, rows, columns, elements, bytes: rows.saturating_mul(columns).saturating_mul(count).saturating_mul(4), ..Parameter::default() }
}

#[test]
fn structures_list_the_kinds_of_their_words() {
    let whole = Parameter { class: 0, kind: 2, rows: 1, columns: 1, bytes: 4, ..Parameter::default() };
    let pair = Parameter { class: 1, kind: 3, rows: 1, columns: 2, bytes: 8, ..Parameter::default() };
    let both = Parameter { class: 5, members: 2, children: vec![0, 1], bytes: 12, ..Parameter::default() };
    let text = Parameter { class: 4, kind: 4, bytes: 4, ..Parameter::default() };
    let table = Table { parameters: vec![whole, pair, both, text], ..Table::default() };
    assert_eq!(table.kinds(2), Some(vec![Kind::Int, Kind::Float, Kind::Float]));
    assert_eq!(table.sort(2), Sort::Numbers);
    assert_eq!(table.sort(3), Sort::Text);
}

proptest! {
    #[test]
    fn conversions_keep_small_integers(value in -100_000i32..100_000) {
        let float = convert(value.cast_unsigned(), Kind::Int, Kind::Float);
        prop_assert_eq!(convert(float, Kind::Float, Kind::Int), value.cast_unsigned());
        prop_assert_eq!(convert(float, Kind::Float, Kind::Bool), u32::from(value != 0));
    }

    #[test]
    fn only_numbers_are_numeric(class in 0u32..6, kind in 0u32..6, columns in 1u32..=4, elements in 0u32..3) {
        let shape = Shape::of(&Parameter { class, kind, rows: 1, columns, elements, bytes: 16, ..Parameter::default() });
        prop_assert_eq!(shape.numeric(), class < 4);
        prop_assert_eq!(shape.color(), class == 1 && elements == 0 && columns >= 3 && kind == 3);
        prop_assert_eq!(shape.packed_color(), class == 0 && kind == 2 && elements == 0 && columns == 1);
    }

    #[test]
    fn colors_come_back(color in any::<u32>()) {
        prop_assert_eq!(packed(unpacked(color)), color);
    }

    #[test]
    fn matrix_arrays_go_down_the_columns(rows in 1u32..=4, columns in 1u32..=4, elements in 0u32..4) {
        let shape = Shape::of(&matrix(rows, columns, elements));
        let mut all = shape.visited(u32::MAX);
        if rows > 1 && columns > 0 {
            prop_assert_eq!(all[1], columns);
        }
        all.sort_unstable();
        prop_assert_eq!(all, (0..shape.words).collect::<Vec<_>>());
    }
}
