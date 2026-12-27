//! アダプターの問いを、IDirect3D8 が一つの表と小さな答えの表で動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use super::*;
use crate::common::table::Object;
use crate::d3d8::adapter::DeviceType;
use crate::d3d8::adapter::tests::TABLES;
use crate::d3d8::resource::tests::Thing;
use crate::d3d8::words::read_words;

const FACTORY: ComObject = ComObject(1);
const OTHER: ComObject = ComObject(2);
const OUT: u32 = 0x1000;
const LENGTH: usize = 0x500;
const SHOWN: [u32; 4] = [800, 600, 70, 22];

struct World {
    objects: Table<Thing>,
    env: BTreeMap<u32, u8>,
}

impl World {
    fn new() -> World {
        let objects = [(FACTORY.0, Object::new(1, None, Thing::Factory)), (OTHER.0, Object::new(1, None, Thing::Device))].into_iter().collect();
        World { objects, env: (OUT..).take(LENGTH).map(|at| (at, 0xee)).collect() }
    }

    fn lent(&mut self) -> Adapters<'_, Thing> {
        let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        Adapters { objects: &self.objects, tables: &TABLES, shown: SHOWN, monitor: 0x77, guest: Guest::new(&mut self.env, process) }
    }

    fn word(&mut self, at: u32) -> u32 {
        let [word] = read_words(&mut self.lent().guest, Va::new(at)).expect("読める番地");
        word
    }
}

fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

fn stopped(case: D3d8Case) -> Result<Answer, Halt> {
    Err(Halt::Refused(case.into()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_a_factory_answers(adapter in 0u32..3) {
        let mut world = World::new();
        let here = adapter == 0;
        prop_assert_eq!(get_adapter_count(world.lent(), (FACTORY,)), answer(1));
        prop_assert_eq!(get_adapter_count(world.lent(), (OTHER,)), stopped(D3d8Case::NotDirect3dObject));
        prop_assert_eq!(register_software_device(world.lent(), (FACTORY, Va::new(0))), answer(INVALIDCALL));
        prop_assert_eq!(get_adapter_monitor(world.lent(), (FACTORY, Index(adapter))), answer(if here { 0x77 } else { 0 }));
        let checked = check_device_type(world.lent(), (FACTORY, Index(adapter), ValueType(1), D3dFormat(22), D3dFormat(22), Bool32(0)));
        prop_assert_eq!(checked, answer(if here { D3D_OK } else { INVALIDCALL }));
        let format = check_device_format(world.lent(), (FACTORY, Index(adapter), ValueType(1), D3dFormat(22), Flags(0), ValueType(3), D3dFormat(20)));
        prop_assert_eq!(format, if here { stopped(D3d8Case::UnmeasuredCheck) } else { answer(INVALIDCALL) });
        let sampled = check_device_multi_sample_type(world.lent(), (FACTORY, Index(adapter), ValueType(1), D3dFormat(21), Bool32(1), ValueType(0)));
        prop_assert_eq!(sampled, answer(if here { D3D_OK } else { INVALIDCALL }));
        let depth = check_depth_stencil_match(world.lent(), (OTHER, Index(adapter), ValueType(1), D3dFormat(22), D3dFormat(22), D3dFormat(75)));
        prop_assert_eq!(depth, stopped(D3d8Case::NotDirect3dObject));
    }

    #[test]
    fn modes_are_listed(index in 0u32..6, adapter in 0u32..2) {
        let mut world = World::new();
        let listed = adapter == 0 && index < 4;
        prop_assert_eq!(get_adapter_mode_count(world.lent(), (FACTORY, Index(adapter))), answer(if adapter == 0 { 4 } else { 0 }));
        prop_assert_eq!(enum_adapter_modes(world.lent(), (FACTORY, Index(adapter), Index(index), Va::new(OUT))), answer(if listed { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(OUT) == 0xeeee_eeee, !listed);
        prop_assert_eq!(get_adapter_display_mode(world.lent(), (FACTORY, Index(adapter), Va::new(OUT))), answer(if adapter == 0 { D3D_OK } else { INVALIDCALL }));
        if adapter == 0 {
            prop_assert_eq!(world.word(OUT), SHOWN[0]);
        }
    }

    #[test]
    fn the_identifier_is_written_or_zeroed(flags in 0u32..3) {
        let mut world = World::new();
        prop_assert_eq!(get_adapter_identifier(world.lent(), (FACTORY, Index(1), Flags(flags), Va::new(OUT))), answer(INVALIDCALL));
        prop_assert_eq!(world.word(OUT), 0);
        prop_assert_eq!(get_adapter_identifier(world.lent(), (FACTORY, Index(0), Flags(flags), Va::new(OUT))), answer(if flags == 0 { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(OUT), if flags == 0 { u32::from(b'a') } else { 0 });
    }

    #[test]
    fn caps_are_written(kind in 0u32..4) {
        let mut world = World::new();
        let made = get_adapter_caps(world.lent(), (FACTORY, Index(0), ValueType(kind), Va::new(OUT)));
        if let Some(caps) = TABLES.adapter_caps(DeviceType(kind)) {
            prop_assert_eq!(made, answer(caps.answer.code()));
            prop_assert_eq!(world.word(OUT), caps.words[0]);
        } else {
            prop_assert_eq!(made, stopped(D3d8Case::UnmeasuredCheck));
        }
    }
}
