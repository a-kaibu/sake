//! 立体の箱の Lock と、書き換えた直方体。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::{POOL_DEFAULT, POOL_MANAGED, USAGE_DYNAMIC};
use crate::d3d9::texture::Form;
use crate::d3d9::world::{AT, DEVICE, MEMORY, World, answer, locked_texture};

const TEXTURE: u32 = 2;
const LEVEL: u32 = 3;
const OUT: u32 = AT;
const BOX: u32 = AT.wrapping_add(0x100);

fn managed() -> World {
    locked_texture(TEXTURE, Form::Volume, POOL_MANAGED, 0)
}

/// 左・上・右・下・手前・奥の六語で、左上手前が (`left`, 0, `front`) の 1×1×1 の直方体を `BOX` に置く。
fn voxel(world: &mut World, left: u32, front: u32) {
    world.put(BOX, &[left, 0, left.wrapping_add(1), 1, front, front.wrapping_add(1)]);
}

fn boxes(world: &mut World) -> usize {
    texture_mut(&mut world.objects, TEXTURE).map(|texture| texture.take_boxes().len()).expect("テクスチャ")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_box_lock_hands_out_the_corner(left in 0u32..4, front in 0u32..2) {
        let mut world = managed();
        let this = ComObject(TEXTURE);
        boxes(&mut world);
        voxel(&mut world, left, front);
        prop_assert_eq!(lock_texture_box(world.lent(), (this, Index(0), Va::new(OUT), Va::new(BOX), Flags(0))), answer(D3D_OK));
        let corner = MEMORY.wrapping_add(front.wrapping_mul(64)).wrapping_add(left.wrapping_mul(4));
        prop_assert_eq!(world.words::<3>(OUT), [16, 64, corner]);
        prop_assert_eq!(lock_texture_box(world.lent(), (this, Index(0), Va::new(OUT), Va::new(0), Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(unlock_texture_box(world.lent(), (this, Index(0))), answer(D3D_OK));
        prop_assert_eq!(unlock_texture_box(world.lent(), (this, Index(0))), answer(INVALIDCALL));
        prop_assert_eq!(boxes(&mut world), 1);
        let mut default = locked_texture(TEXTURE, Form::Volume, POOL_DEFAULT, 0);
        prop_assert_eq!(lock_texture_box(default.lent(), (this, Index(0), Va::new(OUT), Va::new(0), Flags(0))), answer(INVALIDCALL));
        prop_assert_eq!(default.words::<3>(OUT), [0, 0, 0]);
        let mut dynamic = locked_texture(TEXTURE, Form::Volume, POOL_DEFAULT, USAGE_DYNAMIC);
        prop_assert_eq!(lock_texture_box(dynamic.lent(), (this, Index(0), Va::new(OUT), Va::new(0), Flags(0))), answer(D3D_OK));
    }

    #[test]
    fn a_volume_object_points_at_its_level(level in 1u32..100) {
        let mut world = managed();
        let this = ComObject(LEVEL);
        prop_assert_eq!(volume_of(&world.objects, DEVICE).map(|volume| volume.level), Err(refused(D3d9Case::NotTexture)));
        prop_assert_eq!(get_volume_desc(world.lent(), (this, Va::new(OUT))), answer(D3D_OK));
        let desc = world.words::<7>(OUT);
        prop_assert_eq!(&desc[4..], &[4, 4, 2]);
        prop_assert_eq!(lock_volume(world.lent(), (this, Va::new(OUT), Va::new(0), Flags(0))), answer(D3D_OK));
        prop_assert_eq!(unlock_volume(world.lent(), (this,)), answer(D3D_OK));
        prop_assert_eq!(unlock_texture_box(world.lent(), (ComObject(TEXTURE), Index(level))), answer(INVALIDCALL));
    }

    #[test]
    fn a_dirty_box_stays_inside_the_level(left in 0u32..6) {
        let mut world = managed();
        let this = ComObject(TEXTURE);
        boxes(&mut world);
        voxel(&mut world, left, 0);
        let answered = if left < 4 { D3D_OK } else { INVALIDCALL };
        prop_assert_eq!(add_dirty_box(world.lent(), (this, Va::new(BOX))), answer(answered));
        prop_assert_eq!(boxes(&mut world), usize::from(left < 4));
    }
}
