//! 画面の間の転送の性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::drawing::testing::{Counted, DC, canvas, lent};
use crate::drawing::texts::{Remembering, around, remember};

/// `SRCCOPY`。
const SRC_COPY: u32 = 0x00CC_0020;
/// `PATCOPY`。
const PAT_COPY: u32 = 0x00F0_0021;

fn blt(memory: &mut Counted, (dc, source): (u32, u32), side: i32, rop: u32) -> Result<u32, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(side), Extent(side), Hdc(source), Coord(0), Coord(0), RasterOp(rop));
    bit_blt(lent(&mut canvas(), memory), args).map(|answer| answer.value)
}

fn stretch(memory: &mut Counted, dc: u32, (width, from): (i32, i32)) -> Result<u32, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(width), Extent(4), Hdc(DC), Coord(0), Coord(0), Extent(from), Extent(from), RasterOp(SRC_COPY));
    stretch_blt(lent(&mut canvas(), memory), args).map(|answer| answer.value)
}

proptest! {
    #[test]
    fn a_copy_counts_the_copied_pixels(side in 1..9_i32) {
        let mut memory = Counted::new(BTreeMap::new());
        prop_assert_eq!(blt(&mut memory, (DC, DC), side, SRC_COPY), Ok(TRUE));
        prop_assert!(memory.drawn > 0);
    }

    #[test]
    fn a_pattern_rop_does_not_need_a_source_to_be_drawn(side in 1..9_i32) {
        let mut memory = Counted::new(BTreeMap::new());
        prop_assert_eq!(blt(&mut memory, (DC, DC), side, PAT_COPY), Ok(TRUE));
    }

    #[test]
    fn a_source_rop_refuses_a_null_source(side in 1..9_i32) {
        let mut memory = Counted::new(BTreeMap::new());
        prop_assert_eq!(blt(&mut memory, (DC, 0), side, SRC_COPY), Err(refused(Gdi32Case::RopWithSourceNullDc)));
        prop_assert!(source_target(&canvas(), Hdc(DC)).is_ok());
        prop_assert!(!selects_default_bitmap(&canvas(), Hdc(DC)));
    }

    #[test]
    fn nothing_to_stretch_answers_without_drawing(width in -3..9_i32, from in 1..5_i32) {
        let mut memory = Counted::new(BTreeMap::new());
        prop_assert_eq!(stretch(&mut memory, DC, (width, from)), Ok(TRUE));
        prop_assert_eq!(nothing_to_stretch(Hdc(DC), Extent(width), Extent(4)).is_some(), width <= 0);
        prop_assert_eq!(stretch(&mut memory, 0, (width, from)), Ok(FALSE));
    }

    #[test]
    fn a_copy_takes_the_texts_along(left in 0..4_i64, top in 0..4_i64) {
        let mut table = canvas();
        let mut memory = Counted::new(BTreeMap::new());
        let target = draw_target(&table, Hdc(DC)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        let area = Area { left, top, right: left.saturating_add(2), bottom: top.saturating_add(2) };
        let mut guest = Guest::sole(&mut memory);
        prop_assert!(remember(&mut table, &mut guest, (target.dc.surface(), &target.pixels), area, Some(vec![65])).is_ok());
        prop_assert_eq!(table.memory_texts(Hgdi(7)).len(), 1);
        let taken = carried(&mut table, &mut guest, &target, (&target, area), Point { x: 0, y: 0 }).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert!(carry(&mut table, &mut guest, &target, taken).is_ok());
        prop_assert_eq!(around(&[area]), Some(area));
    }
}
