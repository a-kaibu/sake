//! アダプターの問いを、装置の表と小さな答えの表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::adapter::tests::TABLES;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World};

const FACTORY: ComObject = ComObject(2);
const OTHER: ComObject = ComObject(DEVICE);

fn world() -> World {
    World::with([(FACTORY.0, Kind::Factory)])
}

fn lent(world: &mut World) -> Adapters<'_> {
    let calling = world.lent();
    Adapters { objects: calling.objects, tables: &TABLES, monitor: 0x77, guest: calling.guest }
}

fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

fn stopped(case: D3d9Case) -> Result<Answer, Halt> {
    Err(refused(case))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn only_a_factory_answers(adapter in 0u32..3) {
        let mut world = world();
        let here = adapter == 0;
        prop_assert_eq!(get_adapter_count(lent(&mut world), (FACTORY,)), answer(1));
        prop_assert_eq!(get_adapter_count(lent(&mut world), (OTHER,)), stopped(D3d9Case::NotFactory));
        prop_assert_eq!(get_adapter_monitor(lent(&mut world), (FACTORY, Index(adapter))), answer(if here { 0x77 } else { 0 }));
        let typed = check_device_type(lent(&mut world), (FACTORY, Index(adapter), ValueType(1), D3dFormat(22), D3dFormat(22), Bool32(0)));
        prop_assert_eq!(typed, answer(if here { D3D_OK } else { INVALIDCALL }));
        let format = check_device_format(lent(&mut world), (FACTORY, Index(adapter), ValueType(1), D3dFormat(22), Flags(0), ValueType(3), D3dFormat(20)));
        prop_assert_eq!(format, if here { stopped(D3d9Case::UnmeasuredCheck) } else { answer(INVALIDCALL) });
        let depth = check_depth_stencil_match(lent(&mut world), (OTHER, Index(adapter), ValueType(1), D3dFormat(22), D3dFormat(22), D3dFormat(75)));
        prop_assert_eq!(depth, stopped(D3d9Case::NotFactory));
        let converted = check_device_format_conversion(lent(&mut world), (FACTORY, Index(adapter), ValueType(1), D3dFormat(21), D3dFormat(22)));
        prop_assert_eq!(converted, if here { answer(common::Answer::NotAvailable.code()) } else { stopped(D3d9Case::UnmeasuredCheck) });
    }

    #[test]
    fn modes_are_listed(index in 0u32..4, adapter in 0u32..2, format in 22u32..24) {
        let mut world = world();
        let here = adapter == 0;
        let known = format == 22;
        let counted = get_adapter_mode_count(lent(&mut world), (FACTORY, Index(adapter), D3dFormat(format)));
        let wanted = if !here { answer(0) } else if known { answer(2) } else { stopped(D3d9Case::UnmeasuredCheck) };
        prop_assert_eq!(counted, wanted);
        let listed = here && index < 2;
        let enumerated = enum_adapter_modes(lent(&mut world), (FACTORY, Index(adapter), D3dFormat(format), Index(index), Va::new(AT)));
        let wanted = if known { answer(if listed { D3D_OK } else { INVALIDCALL }) } else { stopped(D3d9Case::UnmeasuredCheck) };
        prop_assert_eq!(enumerated, wanted);
        prop_assert_eq!(world.word(AT) == 0, !(known && listed));
        let shown = get_adapter_display_mode(lent(&mut world), (FACTORY, Index(adapter), Va::new(AT)));
        prop_assert_eq!(shown, answer(if here { D3D_OK } else { INVALIDCALL }));
        if here {
            prop_assert_eq!(world.words::<4>(AT), TABLES.display_mode);
        }
        let unwritable = get_adapter_display_mode(lent(&mut world), (FACTORY, Index(0), Va::new(NOWHERE)));
        prop_assert_eq!(unwritable, stopped(D3d9Case::UnwritableOut));
    }

    #[test]
    fn the_identifier_is_written(flags in 0u32..4, adapter in 0u32..2) {
        let mut world = world();
        let done = get_adapter_identifier(lent(&mut world), (FACTORY, Index(adapter), Flags(flags), Va::new(AT)));
        let wanted = if adapter != 0 || flags == 1 { answer(INVALIDCALL) } else if flags == 0 { answer(D3D_OK) } else { stopped(D3d9Case::IdentifierFlags) };
        prop_assert_eq!(done, wanted);
        prop_assert_eq!(world.word(AT) != 0, adapter == 0 && flags == 0);
    }

    #[test]
    fn caps_are_written(kind in 0u32..4, adapter in 0u32..2) {
        let mut world = world();
        let done = get_adapter_caps(lent(&mut world), (FACTORY, Index(adapter), ValueType(kind), Va::new(AT)));
        let wanted = match (adapter, kind) {
            (0, 1) => answer(D3D_OK),
            (0, 2) => answer(common::Answer::InvalidDevice.code()),
            (0, _) => stopped(D3d9Case::UnmeasuredCheck),
            _ => answer(INVALIDCALL),
        };
        prop_assert_eq!(done, wanted);
        prop_assert_eq!(world.word(AT) == 7, adapter == 0 && kind == 1);
    }

    #[test]
    fn the_quality_is_written_when_asked(ask in any::<bool>(), adapter in 0u32..2) {
        let mut world = world();
        let out = Va::new(if ask { AT } else { 0 });
        let done = check_device_multi_sample_type(lent(&mut world), (FACTORY, Index(adapter), ValueType(1), D3dFormat(21), Bool32(1), ValueType(0), out));
        prop_assert_eq!(done, answer(if adapter == 0 { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(AT), if ask && adapter == 0 { 3 } else { 0 });
    }
}
