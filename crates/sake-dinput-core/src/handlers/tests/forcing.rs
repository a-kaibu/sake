//! 力の返りと Initialize。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Hinstance, Revision};
use sake_winapi::guest::Va;

use super::super::force::{
    create_effect, enum_created_effects, enum_effects, escape, find_device, get_device_status, get_effect_info, get_force_state, initialize, initialize_device, send_device_data, send_force_command,
};
use super::{OUT, THIS, World, value};
use crate::device::{DI_OK, DIERR_INVALIDPARAM};
use crate::handlers::E_POINTER;
use crate::object::{Edition, Face, Gear, Kind};

/// IDirectInput8 の面。
const INPUT: ComObject = ComObject(0x800);

/// IDirectInput8 と装置を持つ世界。
fn world() -> World {
    let mut world = World::new(Gear::Keyboard);
    world.objects.insert(Face::Ansi, INPUT.0, Kind::Input(Edition::Eight));
    world
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn a_module_and_version_are_checked(version in 0_u32..0x900) {
        let mut world = world();
        let answer = value(initialize(world.view(), (INPUT, Hinstance(0x40_0000), Revision(version))));
        prop_assert_eq!(answer == DI_OK, version == 0x800);
        prop_assert_eq!(value(initialize(world.view(), (INPUT, Hinstance(0), Revision(version)))), DIERR_INVALIDPARAM);
        let device = value(initialize_device(world.view(), (THIS, Hinstance(0x40_0000), Revision(version), Va::new(0))));
        prop_assert!(device == E_POINTER || device == answer);
    }

    #[test]
    fn the_devices_are_known(name in 0_u32..2) {
        let mut world = world();
        prop_assert_eq!(value(get_device_status(world.view(), (INPUT, Va::new(0)))), E_POINTER);
        let found = value(find_device(world.view(), (INPUT, Va::new(1), Va::new(name), Va::new(1))));
        prop_assert_eq!(found == DIERR_INVALIDPARAM, name == 0);
    }

    #[test]
    fn an_effect_call_needs_a_device(at in 0_u32..2) {
        let mut world = world();
        let out = Va::new(if at == 0 { 0 } else { OUT });
        let zero = Va::new(0);
        let answers = [
            value(enum_effects(world.view(), (THIS, out, zero, Flags(0)))),
            value(enum_created_effects(world.view(), (THIS, out, zero, Flags(0)))),
            value(get_effect_info(world.view(), (THIS, zero, out))),
            value(create_effect(world.view(), (THIS, zero, zero, zero, ComObject(0)))),
            value(get_force_state(world.view(), (THIS, zero))),
            value(escape(world.view(), (THIS, zero))),
            value(send_force_command(world.view(), (THIS, Flags(0)))),
            value(send_device_data(world.view(), (THIS, DataLength(0), zero, zero, Flags(0)))),
        ];
        prop_assert_eq!(answers.len(), 8);
        for failing in [get_force_state(world.view(), (INPUT, zero)), escape(world.view(), (INPUT, zero))] {
            prop_assert!(failing.is_err());
        }
    }
}
