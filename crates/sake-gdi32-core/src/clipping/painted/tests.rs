//! 領域を塗る関数の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::canvas::Canvas;
use crate::canvas::fake::Fake;
use crate::regions::Regions;
use crate::state::Bitmap;
use crate::tools::Brush;

const DC: u32 = 5;
const BITMAP: Hgdi = Hgdi(7);
const SIDE: i32 = 4;

/// 4x4 の黒いビットマップを選んだ DC と、左上の `side` 四方の領域。
fn canvas(side: i64) -> (Fake, Hrgn) {
    let mut canvas = Fake::default();
    canvas.memory_dc((Hgdi(DC), BITMAP), 4);
    canvas.put_brush(Brush::Solid(crate::colorref::ColorRef::new(0x00FF_FFFF)));
    let region = canvas.add_region(Region::rect(Area { left: 0, top: 0, right: side, bottom: side }).into()).expect("領域");
    (canvas, Hrgn(region.0))
}

fn call(table: &mut Fake, handler: impl FnOnce(Clipping<'_>) -> Result<Answer, Halt>) -> Result<u32, Halt> {
    let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    handler(Clipping { table, guest: Guest::new(&mut memory, process) }).map(|answer| answer.value)
}

/// 白い画素の位置。
fn white(table: &Fake) -> Vec<(i32, i32)> {
    let Some(Bitmap::Device(device)) = table.bitmap(BITMAP) else { return Vec::new() };
    let all = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y)));
    all.zip(&device.pixels).filter(|(_, pixel)| pixel.red == 0xFF).map(|(at, _)| at).collect()
}

fn square(side: i32) -> Vec<(i32, i32)> {
    (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))).filter(|&(x, y)| x < side && y < side).collect()
}

proptest! {
    #[test]
    fn a_region_is_filled_painted_and_inverted(side in 0_i32..6) {
        let (mut table, region) = canvas(side.into());
        prop_assert_eq!(call(&mut table, |lent| fill_rgn(lent, (Hdc(DC), region, Hbrush(1)))), Ok(1));
        prop_assert_eq!(white(&table), square(side));
        prop_assert_eq!(call(&mut table, |lent| invert_rgn(lent, (Hdc(DC), region))), Ok(1));
        prop_assert_eq!(white(&table), Vec::new());
        prop_assert_eq!(call(&mut table, |lent| paint_rgn(lent, (Hdc(DC), region))), Ok(1));
        prop_assert_eq!(white(&table), square(side));
    }

    #[test]
    fn a_frame_leaves_the_middle(side in 3_i32..=SIDE) {
        let (mut table, region) = canvas(side.into());
        prop_assert_eq!(call(&mut table, |lent| frame_rgn(lent, (Hdc(DC), region, Hbrush(1), Extent(1), Extent(1)))), Ok(1));
        let edge: Vec<_> = square(side).into_iter().filter(|&(x, y)| x == 0 || y == 0 || x == side.saturating_sub(1) || y == side.saturating_sub(1)).collect();
        prop_assert_eq!(white(&table), edge);
    }

    #[test]
    fn null_draws_nothing(dc in prop_oneof![Just(0), Just(DC)]) {
        let (mut table, _) = canvas(4);
        prop_assert_eq!(call(&mut table, |lent| invert_rgn(lent, (Hdc(dc), Hrgn(0)))), Ok(0));
        prop_assert_eq!(white(&table), Vec::new());
    }
}
