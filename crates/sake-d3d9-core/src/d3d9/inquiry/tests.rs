//! 装置とスワップチェーンを読む方法の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::calling::device_mut;
use crate::d3d9::chain::Backs;
use crate::d3d9::present::Present;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World, plain};

const FACTORY: u32 = 40;
pub(crate) const CHAIN: u32 = 41;
const BACK: u32 = 42;
const DEPTH: u32 = 43;

pub(crate) fn settled() -> Present {
    Present::from_words([4, 4, 22, 1, 0, 0, 1, 7, 1, 0, 0, 0, 0, 0]).expect("測った設定")
}

pub(in crate::d3d9) fn world() -> World {
    let chain = Chain { device: DEVICE, settled: settled(), backs: Backs { first: BACK, flip: None } };
    let mut world = World::with([(FACTORY, Kind::Factory), (CHAIN, Kind::SwapChain(chain)), (BACK, plain(0, 0x3000)), (DEPTH, plain(0, 0x3100))]);
    let device = device_mut(&mut world.objects, DEVICE).expect("装置");
    (device.factory, device.chain, device.target, device.depth) = (FACTORY, CHAIN, BACK, Some(DEPTH));
    device.creation = [0, 1, 7, 0x40];
    world
}

pub(crate) fn answer(value: u32) -> Result<Answer, Halt> {
    Ok(Answer::new(value))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn the_first_swap_chain_is_lent(index in 0u32..3) {
        let mut world = world();
        let refs = world.refs(CHAIN);
        let done = get_swap_chain(world.lent(), (ComObject(DEVICE), Index(index), Va::new(AT)));
        prop_assert_eq!(done, answer(if index == 0 { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(AT), if index == 0 { CHAIN } else { 0 });
        prop_assert_eq!(world.refs(CHAIN) != refs, index == 0);
        prop_assert_eq!(get_chain_device(world.lent(), (ComObject(CHAIN), Va::new(AT))), answer(D3D_OK));
        prop_assert_eq!(world.word(AT), DEVICE);
        let refs = world.refs(CHAIN);
        prop_assert!(matches!(get_swap_chain(world.lent(), (ComObject(DEVICE), Index(0), Va::new(NOWHERE))), Err(Halt::Fault(_))));
        prop_assert_eq!(world.refs(CHAIN), refs);
    }

    #[test]
    fn back_buffers_are_numbered(index in 0u32..3, kind in 0u32..6, swap in 0u32..2) {
        let mut world = world();
        let out = Va::new(AT);
        let found = get_chain_back_buffer(world.lent(), (ComObject(CHAIN), Index(index), ValueType(kind), out));
        let wanted = if kind > MOST_KIND { Err(refused(D3d9Case::BackBufferIndex)) } else { answer(if index == 0 { D3D_OK } else { INVALIDCALL }) };
        prop_assert_eq!(found, wanted);
        let found = get_back_buffer(world.lent(), (ComObject(DEVICE), Index(swap), Index(index), ValueType(0), out));
        prop_assert_eq!(found, answer(if swap == 0 && index == 0 { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(AT), if swap == 0 && index == 0 { BACK } else { 0 });
    }

    #[test]
    fn render_targets_are_numbered(index in 0u32..7) {
        let mut world = world();
        world.put(AT, &[9]);
        let found = get_render_target(world.lent(), (ComObject(DEVICE), Index(index), Va::new(AT)));
        let (wanted, word) = match index {
            0 => (answer(D3D_OK), BACK),
            TARGETS => (answer(D3D_OK), DEPTH),
            1..TARGETS => (answer(NOTFOUND), 0),
            _ => (Err(refused(D3d9Case::TargetIndex)), 9),
        };
        prop_assert_eq!(found, wanted);
        prop_assert_eq!(world.word(AT), word);
    }

    #[test]
    fn only_the_asked_kind_answers(this in prop_oneof![Just(DEVICE), Just(CHAIN)]) {
        let mut world = world();
        let done = get_present_parameters(world.lent(), (ComObject(this), Va::new(AT)));
        prop_assert_eq!(done, if this == CHAIN { answer(D3D_OK) } else { Err(refused(D3d9Case::NotSwapChain)) });
        if this == CHAIN {
            prop_assert_eq!(world.words::<14>(AT), settled().words());
        }
    }

    #[test]
    fn the_device_tells_how_it_was_made(scene in any::<bool>(), lost in any::<bool>()) {
        let mut world = world();
        let device = device_mut(&mut world.objects, DEVICE).expect("装置");
        (device.state.scene, device.lost) = (scene, lost);
        let this = ComObject(DEVICE);
        prop_assert_eq!(set_dialog_box_mode(world.lent(), (this, Bool32(1))), answer(dialog_answer(scene)));
        prop_assert_eq!(dialog_answer(scene), if scene { INVALIDCALL } else { D3D_OK });
        prop_assert_eq!(test_cooperative_level(world.lent(), (this,)), answer(cooperative_level(lost)));
        prop_assert_eq!(show_cursor(world.lent(), (this, Bool32(1))), answer(0));
        prop_assert_eq!(get_number_of_swap_chains(world.lent(), (this,)), answer(1));
        prop_assert_eq!(get_direct3d(world.lent(), (this, Va::new(AT))), answer(D3D_OK));
        prop_assert_eq!(world.word(AT), FACTORY);
        prop_assert_eq!(get_creation_parameters(world.lent(), (this, Va::new(AT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<4>(AT), [0, 1, 7, 0x40]);
    }
}
