use super::{COLUMN_MATRIX, ROW_MATRIX, Register, Source};
use crate::constants::{Constant, Table as Constants, Type};
use crate::effect::written::Values;
use crate::effect::{Parameter, Table};

/// 2 行 3 列の単精度の行列 {1..6}。
fn matrix() -> Table {
    let parameter = Parameter { class: ROW_MATRIX, kind: 3, rows: 2, columns: 3, bytes: 24, ..Parameter::default() };
    Table { parameters: vec![parameter], top: vec![0], ..Table::default() }
}

fn constant(class: u32, registers: u32) -> Constants {
    let shape = Type { class, kind: 3, rows: 2, columns: 3, elements: 1, members: 0 };
    let constant = Constant { name: 0, set: 2, index: 5, registers, shape, bytes: 24, default: 0, items: Vec::new(), fields: Vec::new() };
    Constants { creator: 0, version: 0, constants: vec![constant], top: vec![0] }
}

fn filled(class: u32, registers: u32) -> Vec<Register> {
    let table = matrix();
    let values = Values::new((1_u8..=6).map(|at| f32::from(at).to_bits()).collect());
    let constants = constant(class, registers);
    let mut found = Vec::new();
    Source { table: &table, values: &values, constants: &constants }.fill(0, 0, &[], &mut found).unwrap();
    found
}

fn words(values: [f32; 4]) -> [u32; 4] {
    values.map(f32::to_bits)
}

#[test]
fn matrices_fill_columns_or_rows() {
    let columns = filled(COLUMN_MATRIX, 3);
    assert_eq!(columns.iter().map(|one| one.register).collect::<Vec<_>>(), [5, 6, 7]);
    assert_eq!(columns[1].words, words([2.0, 5.0, 0.0, 0.0]));
    let rows = filled(ROW_MATRIX, 2);
    assert_eq!(rows[1].words, words([4.0, 5.0, 6.0, 0.0]));
}
