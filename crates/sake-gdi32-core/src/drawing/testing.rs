//! 画素を写す関数の試験の土台。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use sake_ordered::BTreeMap;
use sake_raster::color::Rgb;
use sake_raster::gdi::map::Bits;
use sake_winapi::guest::{Memory, Painting, Va};
use sake_winapi::step::Halt;

use super::dib::Blitting;
use crate::canvas::fake::Fake;
use crate::colorref::ColorRef;
use crate::dc::Hgdi;
use crate::testing::Placed;
use crate::tools::Brush;

/// 試験の DC。8x8 の黒いビットマップを選び、白いブラシを持つ。
pub(crate) const DC: u32 = 5;

/// 描いた画素の数を覚えるメモリ。
pub(crate) struct Counted {
    placed: Placed,
    pub drawn: u64,
}

impl Counted {
    pub(crate) fn new(bytes: BTreeMap<u32, u8>) -> Self {
        Self { placed: Placed(bytes), drawn: 0 }
    }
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

pub(crate) fn canvas() -> Fake {
    let mut table = Fake::default();
    table.memory_dc((Hgdi(DC), Hgdi(7)), 8);
    table.put_brush(Brush::Solid(ColorRef::of(Rgb { red: 255, green: 255, blue: 255 })));
    table
}

pub(super) fn lent<'a>(table: &'a mut Fake, memory: &'a mut Counted) -> Blitting<'a> {
    Blitting { table, memory, process: ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)), bits: Bits::Narrow }
}
