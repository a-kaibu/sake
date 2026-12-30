//! アルファとキーの転送の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::drawing::testing::{Counted, DC, canvas, lent};

/// 定数 `constant` の `AC_SRC_OVER`。
fn over_with(constant: u8) -> Blend {
    Blend(u32::from_le_bytes([0, 0, constant, 0]))
}

fn alpha(dc: u32, source: u32, side: i32, blend: Blend) -> Result<Answer, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(side), Extent(side), Hdc(source), Coord(0), Coord(0), Extent(side), Extent(side), blend);
    alpha_blend(lent(&mut canvas(), &mut Counted::new(BTreeMap::new())), args)
}

fn keyed(dc: u32, source: u32, side: i32) -> Result<Answer, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(side), Extent(side), Hdc(source), Coord(0), Coord(0), Extent(side), Extent(side), Color(0x00FF_0000));
    transparent_blt(lent(&mut canvas(), &mut Counted::new(BTreeMap::new())), args)
}

proptest! {
    #[test]
    fn a_blend_inside_the_bitmap_succeeds(side in 1..9_i32, constant in any::<u8>()) {
        prop_assert_eq!(alpha(DC, DC, side, over_with(constant)).map(|answer| answer.value), Ok(TRUE));
    }

    #[test]
    fn a_source_outside_the_bitmap_is_invalid(side in 9..20_i32) {
        prop_assert_eq!(alpha(DC, DC, side, over_with(255)), Ok(INVALID));
        prop_assert_eq!(keyed(DC, DC, side), Ok(INVALID));
    }

    #[test]
    fn null_handles_answer_as_windows(side in 1..9_i32) {
        prop_assert_eq!(alpha(DC, 0, side, over_with(1)), Ok(Answer::new(FALSE)));
        prop_assert_eq!(keyed(0, DC, side), Ok(Answer::fail(WinError::INVALID_HANDLE, FALSE)));
    }

    #[test]
    fn a_negative_size_is_invalid_for_alpha_only(side in -9..0_i32) {
        prop_assert_eq!(alpha(DC, DC, side, over_with(1)), Ok(INVALID));
        prop_assert_eq!(keyed(DC, DC, side), Ok(Answer::new(FALSE)));
    }

    #[test]
    fn an_opaque_source_covers_the_target(blue in any::<u8>(), green in any::<u8>(), red in any::<u8>()) {
        let [b, g, r, _] = over([blue, green, red, 255], [1, 2, 3, 4]);
        prop_assert_eq!([b, g, r], [blue, green, red]);
    }
}
