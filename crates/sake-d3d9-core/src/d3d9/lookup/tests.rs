//! テクスチャと面の引き方。

use proptest::prelude::*;

use super::*;
use crate::d3d9::world::{DEVICE, textured};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn images_are_found_through_their_texture(at in 2u32..100, pool in 0u32..4) {
        let level = at.wrapping_add(1);
        let mut world = textured(at, pool, 0);
        prop_assert_eq!(texture(&world.objects, at).map(|texture| texture.device), Ok(DEVICE));
        prop_assert_eq!(image(&world.objects, level).map(|image| image.shape.pool), Ok(pool));
        let expected = if pool == POOL_DEFAULT { Class::Texture } else { Class::Memory };
        prop_assert_eq!(class(&world.objects, level), Ok(expected));
        prop_assert_eq!(image(&world.objects, at).map(|image| image.shape.pool), Err(refused(D3d9Case::NotSurface)));
        prop_assert_eq!(texture_mut(&mut world.objects, level).map(|texture| texture.device), Err(refused(D3d9Case::NotTexture)));
    }
}
