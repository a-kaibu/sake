//! 定数を畳むときの、0 と非正規化数の扱い (`guest/d3dcasfloat.c`)。

use crate::lower::code::Cell;

/// 小数の計算に渡る定数。非正規化数は、同じ符号の 0 として読む。
///
/// # 契約
/// - 後: 非正規化数でない値は変わらない @test(flushing_keeps_normal_words)
#[flux_rs::spec(fn(Vec<Cell>[@n]) -> Vec<Cell>)]
pub(in crate::lower) fn operands(cells: Vec<Cell>) -> Vec<Cell> {
    cells.into_iter().map(|cell| cell.as_real().filter(|value| value.is_subnormal()).map_or(cell, |value| Cell::real(0.0_f32.copysign(value)))).collect()
}

/// 小数の値を一つにまとめた式の値。全部が定数なら畳まれ、0 と非正規化数は正の 0 になる。定数でない成分があれば、ビットを残す。
///
/// # 契約
/// - 後: 定数でない成分のある値は変わらない @test(a_mixed_value_keeps_its_bits)
#[flux_rs::spec(fn(Vec<Cell>[@n]) -> Vec<Cell>)]
pub(in crate::lower) fn folded_value(cells: Vec<Cell>) -> Vec<Cell> {
    if cells.iter().any(|cell| cell.as_real().is_none()) {
        return cells;
    }
    cells.into_iter().map(|cell| if cell.as_real().is_some_and(|value| value == 0.0 || value.is_subnormal()) { Cell::word(0) } else { cell }).collect()
}
