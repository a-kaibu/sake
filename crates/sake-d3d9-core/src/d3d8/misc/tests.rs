//! 装置の細かい方法を、装置一つの表で動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::common::table::Object;
use crate::d3d8::fixed::tests::{DEVICE, TARGET, Thing};
use crate::d3d8::words::read_words;

const OUT: u32 = 0x1000;
const LENGTH: usize = 0x1400;
const NOW: u64 = 123_456_789;

struct World {
    objects: Table<Thing>,
    env: BTreeMap<u32, u8>,
}

impl World {
    fn new() -> World {
        let objects = [(DEVICE.0, Object::new(1, None, Thing::device())), (TARGET, Object::new(1, None, Thing::Other))].into_iter().collect();
        World { objects, env: (OUT..).take(LENGTH).map(|at| (at, 0xee)).collect() }
    }

    fn lent(&mut self) -> Odds<'_, Thing> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        Odds { objects: &mut self.objects, now: NOW, refresh: Refresh(60), guest: Guest::new(&mut self.env, process) }
    }

    fn bytes(&self, from: u32, len: usize) -> Vec<u8> {
        (from..).take(len).filter_map(|at| self.env.get(&at).copied()).collect()
    }
}

fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_fixed_answers(at in 2u32..100, number in any::<u32>()) {
        let mut world = World::new();
        prop_assert_eq!(get_available_texture_mem(world.lent(), (DEVICE,)), answer(TEXTURE_MEMORY));
        prop_assert_eq!(resource_manager_discard_bytes(world.lent(), (DEVICE, DataLength(number))), answer(D3D_OK));
        prop_assert_eq!(delete_patch(world.lent(), (DEVICE, Number(number))), answer(INVALIDCALL));
        prop_assert_eq!(draw_patch(world.lent(), (DEVICE, Number(number), Va::new(0), Va::new(0))), answer(FAIL));
        prop_assert_eq!(get_available_texture_mem(world.lent(), (ComObject(at),)), Err(refused(D3d8Case::NotDirect3dObject)));
    }

    #[test]
    fn a_gamma_ramp_comes_back(seed in any::<u8>()) {
        let mut world = World::new();
        prop_assert_eq!(get_gamma_ramp(world.lent(), (DEVICE, Va::new(OUT))), answer(0));
        prop_assert_eq!(world.bytes(OUT, GAMMA), plain_ramp());
        for (at, byte) in (OUT..).zip((0..GAMMA).map(|_| seed)) {
            world.env.insert(at, byte);
        }
        prop_assert_eq!(set_gamma_ramp(world.lent(), (DEVICE, Flags(0), Va::new(OUT))), answer(0));
        world.env.values_mut().for_each(|byte| *byte = 0);
        prop_assert_eq!(get_gamma_ramp(world.lent(), (DEVICE, Va::new(OUT))), answer(0));
        prop_assert_eq!(world.bytes(OUT, GAMMA), vec![seed; GAMMA]);
    }

    #[test]
    fn info_is_zeroed(kind in 0u32..10, size in prop_oneof![0u32..64, Just(INFO_LIMIT + 1)]) {
        let mut world = World::new();
        let made = get_info(world.lent(), (DEVICE, ValueType(kind), Va::new(OUT), DataLength(size)));
        if kind < 8 && size <= INFO_LIMIT {
            prop_assert_eq!(made, answer(if kind < 4 { FAIL } else { FALSE }));
            let len = usize::try_from(size).expect("64 まで");
            prop_assert_eq!(world.bytes(OUT, len), vec![0; len]);
        } else {
            prop_assert_eq!(made, Err(refused(D3d8Case::InfoKind)));
        }
        prop_assert_eq!(validate_device(world.lent(), (DEVICE, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(read_words(&mut world.lent().guest, Va::new(OUT)), Ok([1]));
    }

    #[test]
    fn the_raster_follows_the_clock(at in 0u32..16) {
        let mut world = World::new();
        let out = Va::new(OUT.saturating_add(at.saturating_mul(4)));
        prop_assert_eq!(get_raster_status(world.lent(), (DEVICE, out)), answer(D3D_OK));
        prop_assert_eq!(Some(read_words(&mut world.lent().guest, out).expect("読める番地")), raster_status(NOW, Refresh(60)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4))]

    #[test]
    fn a_lost_device_is_not_reset(lost in any::<bool>()) {
        let mut world = World::new();
        if let Some(Thing::Device(unit)) = world.objects.get_mut(&DEVICE.0).map(|object| &mut object.kind) {
            unit.lost = lost;
        }
        let expected = if lost { 0x8876_0869 } else { D3D_OK };
        prop_assert_eq!(test_cooperative_level(world.lent(), (DEVICE,)).map(|answer| answer.value), Ok(expected));
    }
}
