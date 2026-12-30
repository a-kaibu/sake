//! 原点と束ねる数と覚え書きの大きさの性質の試験。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Extent, Hbitmap, Hdc, Hwnd, Number};
use sake_winapi::guest::{Guest, Va};

use super::*;

/// ウィンドウの DC (1) とビットマップ (2)。
#[derive(Default)]
struct Table {
    batches: BTreeMap<ThreadId, u32>,
    dimension: Option<[i32; 2]>,
}

impl Kept for Table {
    fn surface(&self, dc: Hgdi) -> Option<Surface> {
        (dc == Hgdi(1)).then_some(Surface::Window(Hwnd(7)))
    }

    fn origin(&self, _: Pane) -> Option<(i32, i32)> {
        Some((3, -4))
    }

    fn batch(&self, thread: ThreadId) -> Option<u32> {
        self.batches.get(&thread).copied()
    }

    fn set_batch(&mut self, thread: ThreadId, limit: u32) {
        self.batches.insert(thread, limit);
    }

    fn is_bitmap(&self, bitmap: Hgdi) -> bool {
        bitmap == Hgdi(2)
    }

    fn dimension(&self, _: Hgdi) -> Option<[i32; 2]> {
        self.dimension
    }

    fn set_dimension(&mut self, _: Hgdi, size: [i32; 2]) {
        self.dimension = Some(size);
    }
}

const OUT: u32 = 0x1000;

fn thread() -> ThreadId {
    ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1))
}

fn call<A>(table: &mut Table, memory: &mut BTreeMap<u32, u8>, handler: fn(Extras<'_>, A) -> Result<Answer, Halt>, args: A) -> Result<u32, Halt> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    handler(Extras { kept: table, guest: Guest::new(memory, process), thread: thread() }, args).map(|answer| answer.value)
}

fn told(memory: &BTreeMap<u32, u8>) -> Vec<u8> {
    memory.values().copied().collect()
}

fn bytes([x, y]: [i32; 2]) -> Vec<u8> {
    [x.to_le_bytes(), y.to_le_bytes()].concat()
}

proptest! {
    /// 束ねる数は [`batch_step`] のとおりに変わる。
    #[test]
    fn batch_limit_is_kept(first in 0u32..40, second in 0u32..40) {
        let (mut table, mut memory) = (Table::default(), BTreeMap::new());
        let (next, _) = batch_step(BATCH, first);
        prop_assert_eq!(call(&mut table, &mut memory, gdi_set_batch_limit, (Number(first),)), Ok(batch_step(BATCH, first).1));
        prop_assert_eq!(call(&mut table, &mut memory, gdi_get_batch_limit, ()), Ok(next));
        prop_assert_eq!(call(&mut table, &mut memory, gdi_set_batch_limit, (Number(second),)), Ok(batch_step(next, second).1));
    }

    /// 覚えた大きさは読み返せ、前の大きさが書かれる。ビットマップでなければ何も変えない。
    #[test]
    fn bitmap_dimensions_are_kept(width in any::<i32>(), height in any::<i32>()) {
        let (mut table, mut memory) = (Table::default(), (OUT..OUT + 8).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        let args = (Hbitmap(2), Extent(width), Extent(height), Va::new(OUT));
        prop_assert_eq!(call(&mut table, &mut memory, set_bitmap_dimension_ex, args), Ok(1));
        prop_assert_eq!(told(&memory), bytes([0, 0]));
        prop_assert_eq!(call(&mut table, &mut memory, get_bitmap_dimension_ex, (Hbitmap(2), Va::new(OUT))), Ok(1));
        prop_assert_eq!(told(&memory), bytes([width, height]));
        prop_assert_eq!(call(&mut table, &mut memory, get_bitmap_dimension_ex, (Hbitmap(5), Va::new(OUT))), Ok(0));
    }

    /// ウィンドウの DC の原点はウィンドウに聞く。DC でないハンドルと NULL の出力先は FALSE。
    #[test]
    fn dc_origin_asks_the_window(dc in 0u32..3, null in any::<bool>()) {
        let (mut table, mut memory) = (Table::default(), (OUT..OUT + 8).map(|at| (at, 0)).collect::<BTreeMap<u32, u8>>());
        let out = Va::new(if null { 0 } else { OUT });
        let answer = call(&mut table, &mut memory, get_dc_org_ex, (Hdc(dc), out));
        let written = dc == 1 && !null;
        prop_assert_eq!(answer, Ok(u32::from(written)));
        prop_assert_eq!(told(&memory), bytes(if written { [3, -4] } else { [0, 0] }));
    }
}
