use proptest::prelude::*;
use sake_winapi::args::{Index, Number};
use sake_winapi::guest::Va;

use super::*;
use crate::d3d8::fixed::tests::{AT, DEVICE, World, invalid, ok};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn render_states_come_back(number in 0u32..256, value in any::<u32>()) {
        let mut world = World::new();
        prop_assert_eq!(set_render_state(world.lent(), (DEVICE, Number(number), Number(value))), ok());
        let got = get_render_state(world.lent(), (DEVICE, Number(number), Va::new(AT)));
        let readable = Key::Render(number).initial().is_some();
        prop_assert_eq!(got, if readable { ok() } else { invalid() });
        let written: [u32; 1] = world.read(AT);
        prop_assert_eq!(written, [if readable { value } else { 0 }]);
    }

    #[test]
    fn stage_states_come_back(stage in 0u32..10, number in 0u32..34, value in any::<u32>()) {
        let mut world = World::new();
        prop_assert_eq!(stage_key(Index(stage), Number(number)).is_some(), stage < 8 && number < 30);
        let set = set_texture_stage_state(world.lent(), (DEVICE, Index(stage), Number(number), Number(value)));
        let got = get_texture_stage_state(world.lent(), (DEVICE, Index(stage), Number(number), Va::new(AT)));
        if stage < 8 && number < 30 {
            prop_assert_eq!(set, ok());
            prop_assert_eq!(got, ok());
            let written: [u32; 1] = world.read(AT);
            prop_assert_eq!(written, [value]);
        } else {
            prop_assert_eq!(set, Err(refused(D3d8Case::StateNumber)));
            prop_assert_eq!(got, Err(refused(D3d8Case::StateNumber)));
        }
    }
}
