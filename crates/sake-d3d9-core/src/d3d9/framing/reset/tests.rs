//! Reset の性質。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Hwnd, Index, ValueType};

use super::super::making::CreateDevice;
use super::super::tests::{FACTORY, OUT, Scene, WINDOW, run, scene};
use super::*;
use crate::d3d9::world::AT;

fn words(swap: u32) -> [u32; 14] {
    [0, 0, 0, 0, 0, 0, swap, WINDOW, 1, 1, 77, 0, 0, 0]
}

fn made() -> (Scene, u32) {
    let mut scene = scene();
    scene.world.put(AT, &words(1));
    let step = CreateDevice::start(scene.lent(), (ComObject(FACTORY), Index(0), ValueType(1), Hwnd(WINDOW), Flags(0x40), Va::new(AT), Va::new(OUT))).expect("作れる");
    run(&mut scene, step, CreateDevice::resume).expect("作れる");
    let at = scene.world.word(OUT);
    (scene, at)
}

fn reset(scene: &mut Scene, at: u32) -> Result<Answer, Halt> {
    let step = Reset::start(scene.lent(), (ComObject(at), Va::new(AT)))?;
    run(scene, step, Reset::resume)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_reset_rebuilds_the_surfaces(width in 1u32..16) {
        let (mut scene, at) = made();
        let before = device(&scene.world.objects, at).expect("装置").target;
        let mut asked = words(1);
        (asked[0], asked[1]) = (width, width);
        scene.world.put(AT, &asked);
        prop_assert_eq!(reset(&mut scene, at), Ok(Answer::new(D3D_OK)));
        let found = device(&scene.world.objects, at).expect("装置");
        prop_assert!(!found.lost);
        prop_assert!(found.target == before || found.depth.is_some());
        prop_assert_eq!(scene.world.words::<2>(AT), [width, width]);
    }

    #[test]
    fn a_held_default_resource_loses_the_device(swap in prop_oneof![Just(0u32), Just(1u32)]) {
        let (mut scene, at) = made();
        scene.world.put(AT, &words(swap));
        let answer = reset(&mut scene, at);
        let lost = device(&scene.world.objects, at).expect("装置").lost;
        prop_assert_eq!(lost, swap == 0);
        prop_assert_eq!(answer.expect("答える").value, if swap == 0 { INVALIDCALL } else { D3D_OK });
        prop_assert!(!blocks_reset(&scene.world.objects, at, 0));
    }
}
