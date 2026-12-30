//! メモリの DIB からの転送の性質。

use std::num::NonZeroU32;

use kome::InstanceId;
use proptest::prelude::*;
use sake_winapi::guest::Memory;

use super::*;
use crate::canvas::fake::Fake;
use crate::colorref::ColorRef;
use crate::dc::Hgdi;
use crate::testing::Placed;
use crate::tools::Brush;
use sake_raster::color::Rgb;

const DC: u32 = 5;
const INFO: u32 = 0x1000;
const BITS: u32 = 0x2000;
/// `SRCCOPY`。
const SRC_COPY: u32 = 0x00CC_0020;
/// 転送元の DIB の一辺。
const SIDE: u32 = 4;

/// 描いた画素の数を覚えるメモリ。
struct Counted {
    placed: Placed,
    drawn: u64,
}

impl Memory for Counted {
    fn load(&mut self, process: ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        self.placed.load(process, at, into)
    }

    fn store(&mut self, process: ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        self.placed.store(process, at, bytes)
    }

    fn writable(&mut self, process: ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        self.placed.writable(process, at, len)
    }
}

impl Painting for Counted {
    fn drew(&mut self, pixels: u64) {
        self.drawn = self.drawn.saturating_add(pixels);
    }
}

/// 4x4 の 32 ビットの DIB。
fn memory() -> Counted {
    let header: Vec<u8> = [40, SIDE, SIDE, 0x0020_0001, 0, 0, 0, 0, 0, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    let pixels = vec![0x55; 64];
    let placed = (INFO..).zip(header).chain((BITS..).zip(pixels)).collect();
    Counted { placed: Placed(placed), drawn: 0 }
}

fn canvas() -> Fake {
    let mut table = Fake::default();
    table.memory_dc((Hgdi(DC), Hgdi(7)), 8);
    table.put_brush(Brush::Solid(ColorRef::of(Rgb { red: 255, green: 255, blue: 255 })));
    table
}

fn lent<'a>(table: &'a mut Fake, memory: &'a mut Counted) -> Blitting<'a> {
    Blitting { table, memory, process: ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)) }
}

fn to_device(memory: &mut Counted, dc: u32, (height, start, lines): (u32, u32, u32)) -> Result<u32, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Span(SIDE), Span(height), Coord(0), Coord(0), Number(start), Number(lines), Va::new(BITS), Va::new(INFO), Number(0));
    set_di_bits_to_device(lent(&mut canvas(), memory), args).map(|answer| answer.value)
}

fn stretched(memory: &mut Counted, dc: u32, width: i32) -> Result<u32, Halt> {
    let args = (Hdc(dc), Coord(0), Coord(0), Extent(width), Extent(8), Coord(0), Coord(0), Extent(4), Extent(4), Va::new(BITS), Va::new(INFO), Number(0), RasterOp(SRC_COPY));
    stretch_di_bits(lent(&mut canvas(), memory), args).map(|answer| answer.value)
}

proptest! {
    #[test]
    fn the_answer_counts_the_lines_in_both_ranges(height in 1..6_u32, start in 0..4_u32, lines in 0..4_u32) {
        let mut bytes = memory();
        let lines = lines.min(SIDE.saturating_sub(start));
        let want = start.saturating_add(lines).min(height).saturating_sub(start);
        prop_assert_eq!(to_device(&mut bytes, DC, (height, start, lines)), Ok(want));
        prop_assert_eq!(bytes.drawn > 0, want > 0);
    }

    #[test]
    fn a_stretch_answers_the_image_height(width in -2..9_i32) {
        let mut bytes = memory();
        prop_assert_eq!(stretched(&mut bytes, DC, width), Ok(SIDE));
        prop_assert!(bytes.drawn <= 64);
        if width <= 0 {
            prop_assert_eq!(bytes.drawn, 0);
        }
    }

    #[test]
    fn a_null_dc_answers_zero(width in 0..9_i32) {
        let mut bytes = memory();
        prop_assert_eq!(stretched(&mut bytes, 0, width), Ok(0));
        prop_assert_eq!(to_device(&mut bytes, 0, (4, 0, 4)), Ok(0));
        prop_assert_eq!(bytes.drawn, 0);
    }
}
