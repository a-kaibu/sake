//! Clear。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::USAGE_RENDERTARGET;
use crate::d3d9::world::{AT, DEVICE, World, answer, surface};

const TARGET: u32 = 9;

fn args(count: u32, rects: u32, color: u32) -> (ComObject, DataLength, Va, Flags, Color, SingleBits, Number) {
    (ComObject(DEVICE), DataLength(count), Va::new(rects), Flags(1), Color(color), SingleBits(0), Number(0))
}

fn pixels(world: &mut World) -> Vec<u8> {
    let image = Spot::Surface(TARGET).image_mut(&mut world.objects).expect("面");
    image.pixels.host_mut().expect("ホストの面").pixels().to_vec()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_target_is_painted(color in any::<u32>(), left in -4i32..8, right in -4i32..8) {
        let mut world = World::with([(TARGET, surface(USAGE_RENDERTARGET))]);
        prop_assert_eq!(clear(world.lent(), args(0, 0, color)), answer(D3D_OK));
        prop_assert!(pixels(&mut world).chunks(4).all(|pixel| pixel == color.to_le_bytes()));
        world.put(AT, &[left.cast_unsigned(), 0, right.cast_unsigned(), 1]);
        let other = !color;
        prop_assert_eq!(clear(world.lent(), args(1, AT, other)), answer(D3D_OK));
        let painted = pixels(&mut world).chunks(4).take(4).filter(|pixel| *pixel == other.to_le_bytes()).count();
        let inside = clipped(Rect { left, top: 0, right, bottom: 1 }, Rect { left: 0, top: 0, right: 4, bottom: 4 });
        let width = inside.map_or(0, |part| part.right.saturating_sub(part.left));
        prop_assert_eq!(u32::try_from(painted), Ok(width));
    }
}
