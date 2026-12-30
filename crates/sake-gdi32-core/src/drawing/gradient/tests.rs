//! グラデーションの性質。

use proptest::prelude::*;

use super::*;
use crate::drawing::testing::{Counted, DC, canvas, lent};

const VERTICES: u32 = 0x1000;
const ELEMENTS: u32 = 0x2000;
/// `GRADIENT_FILL_RECT_H`。
const RECT_H: u32 = 0;

/// (0, 0) と (side, side) の頂点と、番号 `second` を持つ矩形の要素。
fn memory(side: i32, second: u32) -> Counted {
    let vertex = |at: i32| [at.to_le_bytes(), at.to_le_bytes(), [0, 0, 0, 0], [0, 0, 0, 0]].concat();
    let vertices = [vertex(0), vertex(side)].concat();
    let elements: Vec<u8> = [0, second].into_iter().flat_map(u32::to_le_bytes).collect();
    Counted::new((VERTICES..).zip(vertices).chain((ELEMENTS..).zip(elements)).collect())
}

fn fill(dc: u32, side: i32, second: u32, mode: u32) -> Result<Answer, Halt> {
    let args = (Hdc(dc), Va::new(VERTICES), DataLength(2), Va::new(ELEMENTS), DataLength(1), Number(mode));
    gradient_fill(lent(&mut canvas(), &mut memory(side, second)), args)
}

proptest! {
    #[test]
    fn a_rectangle_is_painted(side in 1..9_i32, mode in 0..2_u32) {
        prop_assert_eq!(fill(DC, side, 1, mode), Ok(Answer::new(TRUE)));
    }

    #[test]
    fn an_index_past_the_vertices_draws_nothing(side in 1..9_i32, second in 3..100_u32) {
        prop_assert_eq!(fill(DC, side, second, RECT_H), Ok(Answer::new(FALSE)));
    }

    #[test]
    fn a_null_dc_is_invalid(side in 1..9_i32, mode in 3..100_u32) {
        let invalid = Answer::fail(WinError::INVALID_PARAMETER, FALSE);
        prop_assert_eq!(fill(0, side, 1, RECT_H), Ok(invalid));
        prop_assert_eq!(fill(DC, side, 1, mode), Ok(invalid));
    }
}
