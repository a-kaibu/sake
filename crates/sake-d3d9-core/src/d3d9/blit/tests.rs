//! 画素を写す下ごしらえ。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::POOL_SYSTEMMEM;
use crate::d3d9::world::{AT, MEMORY, World, plain};

const FROM: u32 = 2;
const TO: u32 = 3;
const RECT: u32 = AT;
const INTO: u32 = MEMORY.wrapping_add(0x100);

fn two_surfaces() -> World {
    let mut world = World::with([(FROM, plain(POOL_SYSTEMMEM, MEMORY)), (TO, plain(POOL_DEFAULT, INTO))]);
    world.put(MEMORY, &core::array::from_fn::<u32, 16, _>(|index| u32::try_from(index).expect("16 未満")));
    world
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_part_is_copied_between_surfaces(left in 0u32..4, top in 0u32..4) {
        let mut world = two_surfaces();
        let shape = image_shape(&world);
        let part = Rect { left, top, right: left.wrapping_add(1), bottom: top.wrapping_add(1) };
        prop_assert_eq!(copy_part(world.lent(), Source { shape, base: Va::new(MEMORY), part }, Spot::Surface(TO), [0, 0]), Ok(()));
        prop_assert_eq!(world.word(INTO), top.wrapping_mul(4).wrapping_add(left));
        prop_assert_eq!(world.word(INTO.wrapping_add(4)), 0);
    }

    #[test]
    fn texels_share_an_unchanged_copy(value in any::<u32>()) {
        let mut world = two_surfaces();
        world.put(INTO, &[value]);
        let (_, first) = texels(world.lent(), Spot::Surface(TO), D3d9Case::HeldTexels).expect("読める面");
        let (_, second) = texels(world.lent(), Spot::Surface(TO), D3d9Case::HeldTexels).expect("読める面");
        prop_assert!(Rc::ptr_eq(&first, &second));
        prop_assert_eq!(&first[..4], &value.to_le_bytes()[..]);
        prop_assert_eq!(texels(world.lent(), Spot::Surface(FROM), D3d9Case::HeldTexels), Err(refused(D3d9Case::HeldTexels)));
    }

    #[test]
    fn rows_land_in_the_rect(left in 0u32..3, top in 0u32..3, value in any::<u32>()) {
        let mut world = two_surfaces();
        let place = Rect { left, top, right: left.wrapping_add(2), bottom: top.wrapping_add(2) };
        let rows: Vec<u8> = [value; 4].iter().flat_map(|word| word.to_le_bytes()).collect();
        prop_assert_eq!(paste(world.lent(), TO, place, (&rows, 8)), Ok(()));
        let at = INTO.wrapping_add(top.wrapping_mul(16)).wrapping_add(left.wrapping_mul(4));
        prop_assert_eq!(world.words::<2>(at), [value; 2]);
        prop_assert_eq!(world.words::<2>(at.wrapping_add(16)), [value; 2]);
    }

    #[test]
    fn a_part_stays_inside_the_surface(left in 0u32..6, right in 0u32..6) {
        let mut world = two_surfaces();
        let shape = image_shape(&world);
        world.put(RECT, &[left, 0, right, 4]);
        let inside = (left < right && right <= 4).then_some(Rect { left, top: 0, right, bottom: 4 });
        prop_assert_eq!(part_of(&mut world.lent().guest, Va::new(RECT), shape), Ok(inside));
        prop_assert_eq!(part_of(&mut world.lent().guest, Va::new(0), shape), Ok(Some(shape.bounds())));
    }
}

fn image_shape(world: &World) -> Shape {
    crate::d3d9::lookup::image(&world.objects, FROM).expect("面").shape
}
