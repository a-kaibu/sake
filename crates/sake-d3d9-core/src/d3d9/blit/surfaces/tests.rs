//! 面を写す・塗る方法。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::{POOL_MANAGED, USAGE_RENDERTARGET};
use crate::d3d9::world::{DEVICE, MEMORY, World, answer, plain, surface};

const FROM: u32 = 2;
const TO: u32 = 3;
const INTO: u32 = MEMORY.wrapping_add(0x100);
const WHOLE: Va = Va::new(0);

fn pair(from: u32, to: u32) -> World {
    let mut world = World::with([(FROM, plain(from, MEMORY)), (TO, plain(to, INTO))]);
    world.put(MEMORY, &[7; 16]);
    world
}

fn targets() -> World {
    World::with([(FROM, surface(USAGE_RENDERTARGET)), (TO, surface(USAGE_RENDERTARGET))])
}

/// 面 `this` の初めの画素の語。
fn pixel(world: &mut World, this: u32) -> u32 {
    let (_, pixels) = texels(world.lent(), Spot::Surface(this), D3d9Case::HeldTexels).expect("読める面");
    u32::from_le_bytes(pixels[..4].try_into().expect("4 バイト"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_system_memory_is_uploaded(from in 0u32..4, to in 0u32..4) {
        let mut world = pair(from, to);
        let call = (ComObject(DEVICE), ComObject(FROM), WHOLE, ComObject(TO), WHOLE);
        let uploads = (from, to) == (POOL_SYSTEMMEM, POOL_DEFAULT);
        prop_assert_eq!(update_surface(world.lent(), call), answer(if uploads { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(INTO), if uploads { 7 } else { 0 });
    }

    #[test]
    fn only_targets_and_plain_surfaces_are_filled(color in any::<u32>()) {
        let mut world = pair(POOL_MANAGED, POOL_DEFAULT);
        let call = |surface| (ComObject(DEVICE), ComObject(surface), WHOLE, Color(color));
        prop_assert_eq!(color_fill(world.lent(), call(FROM)), answer(INVALIDCALL));
        prop_assert_eq!(color_fill(world.lent(), call(TO)), answer(D3D_OK));
        prop_assert_eq!(world.words::<16>(INTO), [color; 16]);
        let mut hosted = targets();
        prop_assert_eq!(color_fill(hosted.lent(), call(TO)), answer(D3D_OK));
        prop_assert_eq!(pixel(&mut hosted, TO), color);
    }

    #[test]
    fn a_target_is_read_back(color in any::<u32>()) {
        let mut world = World::with([(FROM, surface(USAGE_RENDERTARGET)), (TO, plain(POOL_SYSTEMMEM, INTO))]);
        prop_assert_eq!(color_fill(world.lent(), (ComObject(DEVICE), ComObject(FROM), WHOLE, Color(color))), answer(D3D_OK));
        prop_assert_eq!(get_render_target_data(world.lent(), (ComObject(DEVICE), ComObject(FROM), ComObject(TO))), answer(D3D_OK));
        prop_assert_eq!(world.words::<16>(INTO), [color; 16]);
        prop_assert_eq!(get_render_target_data(world.lent(), (ComObject(DEVICE), ComObject(TO), ComObject(FROM))), Err(refused(D3d9Case::CopyShape)));
    }

    #[test]
    fn a_rect_is_stretched_between_targets(color in any::<u32>(), filter in 1u32..3) {
        let mut world = targets();
        let device = ComObject(DEVICE);
        prop_assert_eq!(color_fill(world.lent(), (device, ComObject(FROM), WHOLE, Color(color))), answer(D3D_OK));
        let call = (device, ComObject(FROM), WHOLE, ComObject(TO), WHOLE, Flags(filter));
        prop_assert_eq!(stretch_rect(world.lent(), call), answer(D3D_OK));
        prop_assert_eq!(pixel(&mut world, TO), color);
        let same = (device, ComObject(FROM), WHOLE, ComObject(FROM), WHOLE, Flags(filter));
        prop_assert_eq!(stretch_rect(world.lent(), same), answer(INVALIDCALL));
    }
}
