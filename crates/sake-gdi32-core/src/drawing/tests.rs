//! 描く関数の入り口の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::clipping::Table as _;
use crate::dc::Hgdi;
use crate::canvas::fake::Fake;
use crate::colorref::ColorRef;
use crate::tools::Brush;
use sake_raster::color::Rgb;

const DC: u32 = 5;
const SIDE: u32 = 8;
/// `PATCOPY`。
const PAT_COPY: u32 = 0x00F0_0021;
/// `SRCCOPY`。
const SRC_COPY: u32 = 0x00CC_0020;

/// 8x8 の黒いビットマップを選び、白いブラシを持つ DC。
fn canvas() -> Fake {
    let mut table = Fake::default();
    table.memory_dc((Hgdi(DC), Hgdi(7)), SIDE);
    table.put_brush(Brush::Solid(ColorRef::of(Rgb { red: 255, green: 255, blue: 255 })));
    table
}

fn run(table: &mut Fake, args: (Hdc, Coord, Coord, Extent, Extent, RasterOp)) -> Result<Answer, Halt> {
    let mut memory = BTreeMap::new();
    let guest = Guest::new(&mut memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    pat_blt(Drawing { table, guest, bits: Bits::Narrow }, args)
}

proptest! {
    #[test]
    fn a_pattern_fill_succeeds_inside_the_bitmap(x in 0..8_i32, y in 0..8_i32, width in 0..8_i32, height in 0..8_i32) {
        let mut table = canvas();
        prop_assert!(draw_target(&table, Hdc(DC)).is_ok());
        let answer = run(&mut table, (Hdc(DC), Coord(x), Coord(y), Extent(width), Extent(height), RasterOp(PAT_COPY)));
        prop_assert_eq!(answer.map(|answer| answer.value), Ok(TRUE));
    }

    #[test]
    fn a_patch_stays_inside_the_clip(x in -4..12_i32, y in -4..12_i32, width in 0..12_i32, height in 0..12_i32) {
        let table = canvas();
        let target = draw_target(&table, Hdc(DC)).map_err(|halt| TestCaseError::fail(format!("{halt:?}")))?;
        prop_assert_eq!(table.dc(Hgdi(DC)).map(|held| target_on(&table, held).is_ok()), Some(true));
        let covered = patch(&target, Bits::Narrow, Point { x, y }, Size { width, height });
        prop_assert_eq!(covered.intersect_region(&target.clip), covered);
    }

    #[test]
    fn a_rop_that_reads_a_source_is_refused(x in 0..8_i32) {
        let mut table = canvas();
        let answer = run(&mut table, (Hdc(DC), Coord(x), Coord(0), Extent(1), Extent(1), RasterOp(SRC_COPY)));
        prop_assert_eq!(answer, Err(Halt::Refused(Gdi32Case::RopWithSource.into())));
        prop_assert_eq!(rop_code(SRC_COPY), 0xCC);
    }
}
