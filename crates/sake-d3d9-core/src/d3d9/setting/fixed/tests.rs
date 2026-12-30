//! 固定の計算の状態を、装置を持つ小さな表で動かす。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{AT, DEVICE, World, answer};

const FROM: u32 = AT;
const OUT: u32 = AT.wrapping_add(0x400);

fn done() -> Result<(u32, Cleanup<Va>), Halt> {
    Ok((D3D_OK, Cleanup::default()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn states_read_back_what_was_set(material in prop::array::uniform17(any::<u32>())) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &material);
        prop_assert_eq!(SetWords::<Material, 17>::run(world.lent(), (device, Va::new(FROM))), done());
        prop_assert_eq!(get_words::<Material>(world.lent(), (device, Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<17>(OUT), material);
        prop_assert_eq!(get_words::<Material>(world.lent(), (ComObject(99), Va::new(OUT))), Err(refused(D3d9Case::NotDirect3dObject)));
    }

    #[test]
    fn a_light_is_off_until_enabled(light in prop::collection::vec(any::<u32>(), LIGHT), enable in any::<u32>()) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        let at = (device, Index(3), Va::new(OUT));
        prop_assert_eq!(get_light(world.lent(), at), answer(INVALIDCALL));
        world.put(FROM, &light);
        prop_assert_eq!(SetLight::run(world.lent(), (device, Index(3), Va::new(FROM))), done());
        prop_assert_eq!(get_light(world.lent(), at), answer(D3D_OK));
        prop_assert_eq!(world.words::<LIGHT>(OUT).to_vec(), light);
        prop_assert_eq!(get_light_enable(world.lent(), at), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), 0);
        prop_assert_eq!(LightEnable::run(world.lent(), (device, Index(3), Bool32(enable))), done());
        prop_assert_eq!(get_light_enable(world.lent(), at), answer(D3D_OK));
        prop_assert_eq!(world.word(OUT), if enable == 0 { 0 } else { LIGHT_ON });
        prop_assert_eq!(LightEnable::run(world.lent(), (device, Index(4), Bool32(enable))), done());
        prop_assert_eq!(get_light(world.lent(), (device, Index(4), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<LIGHT>(OUT), DEFAULT_LIGHT);
    }

    #[test]
    fn transforms_multiply_from_the_left(given in prop::array::uniform16(any::<u32>())) {
        let mut world = World::with([]);
        let device = ComObject(DEVICE);
        world.put(FROM, &given);
        prop_assert_eq!(SetTransform::run(world.lent(), (device, Index(2), Va::new(FROM))), done());
        prop_assert_eq!(get_transform(world.lent(), (device, Index(2), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<16>(OUT), given);
        prop_assert_eq!(MultiplyTransform::run(world.lent(), (device, Index(2), Va::new(FROM))), done());
        prop_assert_eq!(get_transform(world.lent(), (device, Index(2), Va::new(OUT))), answer(D3D_OK));
        prop_assert_eq!(world.words::<16>(OUT), mat_mul(&given, &given));
        prop_assert_eq!(get_transform(world.lent(), (device, Index(1), Va::new(OUT))), Err(refused(D3d9Case::TransformState)));
    }
}
