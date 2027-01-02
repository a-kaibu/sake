//! 定数を畳むときの、0 と非正規化数の扱い (`guest/d3dcasfloat.c`)。

use crate::lower::code::Cell;

/// 小数の計算に渡る定数。非正規化数は、同じ符号の 0 として読む。
///
/// # 契約
/// - 後: 非正規化数でない値は変わらない @test(flushing_keeps_normal_words)
#[flux_rs::spec(fn(Vec<Cell>[@n]) -> Vec<Cell>)]
pub(in crate::lower) fn operands(cells: Vec<Cell>) -> Vec<Cell> {
    cells
        .into_iter()
        .map(|cell| match cell.as_real() {
            Some(value) if value.is_subnormal() => Cell::real(0.0_f32.copysign(value)),
            Some(_) | None => cell,
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::code::Base;
    use proptest::prelude::*;

    fn words(cells: &[Cell]) -> Vec<u32> {
        cells.iter().filter_map(|cell| cell.as_word()).collect()
    }

    proptest! {
        #[test]
        fn flushing_keeps_normal_words(bits in proptest::collection::vec(any::<u32>(), 1..5)) {
            let made = words(&operands(bits.iter().map(|&word| Cell::word(word)).collect()));
            for (&before, &after) in bits.iter().zip(&made) {
                let value = f32::from_bits(before);
                prop_assert_eq!(after, if value.is_subnormal() { before & 0x8000_0000 } else { before });
            }
        }

        #[test]
        fn a_mixed_value_keeps_its_bits(bits in proptest::collection::vec(any::<u32>(), 1..4)) {
            let mut cells: Vec<Cell> = bits.iter().map(|&word| Cell::word(word)).collect();
            cells.push(Cell { base: Base::Lost, ..Cell::word(0) });
            prop_assert_eq!(words(&folded_value(cells)), bits);
        }
    }
}
