//! 引数の値を、定数の表の float4 のレジスタに並べる (guest/d3dxfxpass.golden)。列が先の行列は一列が一本、行が先の行列は
//! 一行が一本で、値の足りない所は 0。配列は要素ごと、構造体は欄の名前ごとに並べる。

use sake_num::{Absent, OrAbsent as _};

use crate::constants;
use crate::effect::values::{Shape, convert, Kind};
use crate::effect::written::Values;
use crate::effect::Table;

/// D3DXPARAMETER_CLASS の行が先の行列。
const ROW_MATRIX: u32 = 2;
/// D3DXPARAMETER_CLASS の列が先の行列。
const COLUMN_MATRIX: u32 = 3;

/// 並べる先の定数の表と、引数。
#[derive(Clone, Copy)]
pub struct Source<'a> {
    /// 効果。
    pub table: &'a Table,
    /// 引数の今の値。
    pub values: &'a Values,
    /// 定数の表。
    pub constants: &'a constants::Table,
}

/// レジスタ `register` の四つの語 (単精度)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Register {
    /// 番号。
    pub register: u32,
    /// 語。
    pub words: [u32; 4],
}

impl Source<'_> {
    /// 表の定数 `constant` に、引数 `parameter` の値を並べて `found` に足す。名前の合う引数や欄が無ければ `None`。
    ///
    /// @test(effect::apply::registers::tests::matrices_fill_columns_or_rows)
    pub fn fill(&self, constant: usize, parameter: u32, names: &[u8], found: &mut Vec<Register>) -> Option<()> {
        let shape = self.constants.constants.get(constant)?;
        let held = self.table.parameters.get(sake_num::host_len(parameter))?;
        if !shape.items.is_empty() {
            for (at, &item) in shape.items.iter().enumerate() {
                let child = held.children.get(at).copied();
                if let Some(child) = child {
                    self.fill(item, child, names, found)?;
                }
            }
            return Some(());
        }
        if !shape.fields.is_empty() {
            for &field in &shape.fields {
                let name = constants::name(names, self.constants.constants.get(field)?.name)?;
                self.fill(field, self.table.by_name(Some(parameter), name)?, names, found)?;
            }
            return Some(());
        }
        let of = Shape::of(held);
        let kind = of.kind?;
        let start = sake_num::host_len(held.at);
        let words = self.values.get(start..start.checked_add(sake_num::host_len(of.words))?)?;
        let cell = |row: u32, column: u32| {
            let inside = row < of.rows.max(1) && column < of.columns.max(1);
            let at = row.checked_mul(of.columns.max(1)).and_then(|at| at.checked_add(column));
            let word = at.filter(|_| inside).and_then(|at| words.get(sake_num::host_len(at))).copied();
            word.map(|word| convert(word, kind, Kind::Float)).absent(Absent::PastEnd, 0)
        };
        for number in 0..shape.registers {
            let lanes = core::array::from_fn(|lane| {
                let lane = sake_num::len32(lane).absent(Absent::PastEnd, 4);
                match shape.shape.class {
                    COLUMN_MATRIX => cell(lane, number),
                    ROW_MATRIX => cell(number, lane),
                    _ if number == 0 => cell(0, lane),
                    _ => 0,
                }
            });
            found.push(Register { register: shape.index.checked_add(number)?, words: lanes });
        }
        Some(())
    }
}

#[cfg(test)]
mod tests;
