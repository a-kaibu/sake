//! テクスチャの段の方法。

use proptest::prelude::*;

use super::*;
use crate::d3d9::cases::D3d9Case;
use crate::d3d9::calling::refused;
use crate::d3d9::image::POOL_DEFAULT;
use crate::d3d9::world::{DEVICE, answer, textured};

const TEXTURE: u32 = 2;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_a_managed_texture_keeps_its_level(lod in any::<u32>()) {
        let texture = ComObject(TEXTURE);
        let mut managed = textured(TEXTURE, POOL_MANAGED, 0);
        prop_assert_eq!(set_lod(managed.lent(), (texture, Number(lod))), answer(0));
        prop_assert_eq!(get_lod(managed.lent(), (texture,)), answer(0));
        let mut default = textured(TEXTURE, POOL_DEFAULT, 0);
        prop_assert_eq!(set_lod(default.lent(), (texture, Number(lod))), answer(0));
        prop_assert_eq!(get_lod(default.lent(), (texture,)), answer(0));
        prop_assert_eq!(get_lod(default.lent(), (ComObject(DEVICE),)), Err(refused(D3d9Case::NotTexture)));
    }

    #[test]
    fn three_filters_are_kept(filter in any::<u32>()) {
        let texture = ComObject(TEXTURE);
        let mut world = textured(TEXTURE, POOL_DEFAULT, 0);
        let kept = if (1..=3).contains(&filter) { (D3D_OK, filter) } else { (INVALIDCALL, 2) };
        prop_assert_eq!(set_auto_gen_filter_type(world.lent(), (texture, Flags(filter))), answer(kept.0));
        prop_assert_eq!(get_auto_gen_filter_type(world.lent(), (texture,)), answer(kept.1));
        prop_assert_eq!(generate_mip_sub_levels(world.lent(), (texture,)), answer(0));
    }
}
