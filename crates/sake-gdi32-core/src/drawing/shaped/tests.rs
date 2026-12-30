//! 形を通す転送の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::drawing::testing::{Counted, DC, canvas, lent};

/// `SRCCOPY` を前景と背景にした ROP4。
const COPY_BOTH: u32 = 0xCCCC_0020;
const POINTS: u32 = 0x3000;

/// 上左・上右・下左の 3 つの点。
fn points((width, height): (i32, i32)) -> Counted {
    let bytes: Vec<u8> = [0, 0, width, 0, 0, height].into_iter().flat_map(i32::to_le_bytes).collect();
    Counted::new((POINTS..).zip(bytes).collect())
}

fn masked(dc: u32, side: i32, mask: u32) -> Result<u32, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(side), Extent(side), Hdc(DC), Coord(0), Coord(0), Hbitmap(mask), Coord(0), Coord(0), RasterOp(COPY_BOTH));
    mask_blt(lent(&mut canvas(), &mut Counted::new(BTreeMap::new())), args).map(|answer| answer.value)
}

fn slanted(dc: u32, mask: u32, side: i32) -> Result<u32, Halt> {
    let args = (Hdc(dc), Va::new(POINTS), Hdc(DC), Coord(0), Coord(0), Extent(side), Extent(side), Hbitmap(mask), Coord(0), Coord(0));
    plg_blt(lent(&mut canvas(), &mut points((4, 4))), args).map(|answer| answer.value)
}

proptest! {
    #[test]
    fn a_mask_blt_without_a_mask_copies(side in -2..9_i32) {
        prop_assert_eq!(masked(DC, side, 0), Ok(TRUE));
    }

    #[test]
    fn a_null_dc_answers_false(side in 1..9_i32) {
        prop_assert_eq!(masked(0, side, 0), Ok(FALSE));
        prop_assert_eq!(slanted(0, 0, side), Ok(FALSE));
    }

    #[test]
    fn a_missing_mask_bitmap_is_refused(side in 1..9_i32) {
        prop_assert_eq!(masked(DC, side, 99), Err(refused(Gdi32Case::MaskNotBitmap)));
    }

    #[test]
    fn a_parallelogram_blt_draws_inside_the_source(side in 1..9_i32) {
        prop_assert_eq!(slanted(DC, 0, side), Ok(TRUE));
        prop_assert_eq!(slanted(DC, 1, side), Err(refused(Gdi32Case::MaskBlt)));
    }
}
