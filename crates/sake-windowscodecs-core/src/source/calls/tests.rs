//! 大きさ・形式・解像度の方法の性質。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::foreign::Lazy;
use crate::grid::Grid;
use crate::object::Face;
use crate::relay::Relay;
use sake_winapi::step::Operation;

/// 写していないビットマップと、ゲストの作った源と、その表。
const THIS: u32 = 0x1000;
const SOURCE: u32 = 0x2000;
const TABLE: u32 = 0x3000;

/// 源の表の番号 `slot` の呼び先。
const fn target(slot: u32) -> u32 {
    slot.saturating_add(0x7000)
}

fn placed() -> BTreeMap<u32, u8> {
    let table = [GET_SIZE, GET_PIXEL_FORMAT, GET_RESOLUTION].into_iter().flat_map(|slot| (Grid { at: TABLE, stride: 4 }.row(slot)..).zip(target(slot).to_le_bytes()));
    (SOURCE..).zip(TABLE.to_le_bytes()).chain(table).collect()
}

/// 方法の借りる状態。
fn reading<'a>(objects: &'a Objects, memory: &'a mut BTreeMap<u32, u8>) -> State<'a> {
    State { objects, guest: Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))), word: sake_winapi::word::Word::Narrow }
}

/// 呼び先と引数。
fn called(step: Result<Step<Invoke, ()>, Halt>) -> Option<(u32, Vec<Argument>)> {
    match step {
        Ok(Step::Ask(call, ())) => Some((call.target, call.args)),
        _ => None,
    }
}

proptest! {
    #[test]
    fn a_guest_bitmap_forwards_to_its_source(first in any::<u32>(), second in any::<u32>()) {
        let mut objects = Objects::default();
        objects.insert(Face::Bitmap, THIS, Object::GuestBitmap(Lazy { source: SOURCE }));
        let mut memory = placed();
        let (first, second) = (Va::new(first), Va::new(second));
        let values = |outs: &[u32]| core::iter::once(SOURCE).chain(outs.iter().copied()).map(Argument::Value).collect::<Vec<_>>();
        let size = Relay::<GetSize>::start(reading(&objects, &mut memory), (ComObject(THIS), first, second));
        prop_assert_eq!(called(size), Some((target(GET_SIZE), values(&[first.get(), second.get()]))));
        let format = Relay::<GetPixelFormat>::start(reading(&objects, &mut memory), (ComObject(THIS), first));
        prop_assert_eq!(called(format), Some((target(GET_PIXEL_FORMAT), values(&[first.get()]))));
        let resolution = Relay::<GetResolution>::start(reading(&objects, &mut memory), (ComObject(THIS), first, second));
        prop_assert_eq!(called(resolution), Some((target(GET_RESOLUTION), values(&[first.get(), second.get()]))));
    }
}
