//! 描く方法の性質。

use proptest::prelude::*;

use super::indexed::{DrawIndexedUp, draw_indexed_primitive};
use sake_winapi::args::D3dFormat;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World};

const OK: u32 = D3D_OK;

fn world(scene: bool) -> World {
    let mut world = World::with([]);
    device_mut(&mut world.objects, DEVICE).expect("装置").state.scene = scene;
    world
}

fn primitive_of(world: &mut World, count: u32) -> Result<Answer, Halt> {
    draw_primitive(world.lent(), (ComObject(DEVICE), ValueType(4), Index(0), DataLength(count)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn nothing_is_drawn_without_work(scene in any::<bool>(), count in 0u32..2) {
        let mut world = world(scene);
        let drawn = primitive_of(&mut world, count);
        if count == 0 {
            prop_assert_eq!(drawn, Ok(Answer::new(OK)));
        } else if scene {
            prop_assert_eq!(drawn, Err(refused(D3d9Case::DrawVertex)));
        } else {
            prop_assert_eq!(drawn, Ok(Answer::new(INVALIDCALL)));
        }
        let indexed = draw_indexed_primitive(world.lent(), (ComObject(DEVICE), ValueType(4), Index(0), Index(0), DataLength(3), Index(0), DataLength(count)));
        prop_assert_eq!(indexed, Ok(Answer::new(INVALIDCALL)));
    }

    #[test]
    fn drawing_from_memory_unbinds_the_stream(scene in any::<bool>(), stride in prop_oneof![Just(0u32), Just(16u32)]) {
        let mut world = world(scene);
        let args = (ComObject(DEVICE), ValueType(4), DataLength(0), Va::new(AT), DataLength(stride));
        let drawn = DrawUp::run(world.lent(), args).map(|(value, _)| value);
        if stride == 0 {
            prop_assert_eq!(drawn, Err(refused(D3d9Case::DrawVertex)));
        } else {
            prop_assert_eq!(drawn, Ok(OK));
        }
        let format = if stride == 0 { 101 } else { 0 };
        let args = (ComObject(DEVICE), ValueType(4), Index(0), DataLength(3), DataLength(0), Va::new(AT), D3dFormat(format), Va::new(AT), DataLength(stride));
        let answer = DrawIndexedUp::run(world.lent(), args).map(|(value, _)| value);
        prop_assert_eq!(answer, Ok(if stride == 0 { INVALIDCALL } else { 0x8000_4005 }));
    }
}
