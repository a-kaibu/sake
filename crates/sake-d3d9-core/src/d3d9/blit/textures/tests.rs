//! テクスチャの画素の写し。

use proptest::prelude::*;

use super::*;
use crate::d3d9::image::POOL_MANAGED;
use crate::d3d9::world::{DEVICE, MEMORY, World, answer, guest_texture};

const FROM: u32 = 2;
const TO: u32 = 3;
const INTO: u32 = MEMORY.wrapping_add(0x100);

fn pair(form: Form, from: u32, to: u32) -> World {
    let mut world = World::with([(FROM, guest_texture(form, from, 0, MEMORY)), (TO, guest_texture(form, to, 0, INTO))]);
    world.put(MEMORY, &[7; 32]);
    world
}

fn upload(world: &mut World) -> Result<Answer, Halt> {
    update_texture(world.lent(), (ComObject(DEVICE), ComObject(FROM), ComObject(TO)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_soiled_part_is_updated(from in 0u32..4, to in 0u32..4) {
        let mut world = pair(Form::Flat, from, to);
        let uploads = (from, to) == (POOL_SYSTEMMEM, POOL_DEFAULT);
        prop_assert_eq!(upload(&mut world), answer(if uploads { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(INTO), if uploads { 7 } else { 0 });
        world.put(INTO, &[0]);
        prop_assert_eq!(upload(&mut world), answer(if uploads { D3D_OK } else { INVALIDCALL }));
        prop_assert_eq!(world.word(INTO), 0);
    }

    #[test]
    fn a_volume_box_is_copied(value in any::<u32>()) {
        let mut world = pair(Form::Volume, POOL_SYSTEMMEM, POOL_DEFAULT);
        world.put(MEMORY.wrapping_add(64), &[value]);
        prop_assert_eq!(upload(&mut world), answer(D3D_OK));
        prop_assert_eq!(world.word(INTO), 7);
        prop_assert_eq!(world.word(INTO.wrapping_add(64)), value);
    }

    #[test]
    fn the_shown_copy_follows_the_soiled_part(value in any::<u32>()) {
        let mut world = World::with([(FROM, guest_texture(Form::Flat, POOL_MANAGED, 0, MEMORY))]);
        world.put(MEMORY, &[value]);
        prop_assert_eq!(refresh(world.lent(), FROM), Ok(()));
        let shown = texture(&world.objects, FROM).map(|texture| texture.shown[..4].to_vec());
        prop_assert_eq!(shown, Ok(value.to_le_bytes().to_vec()));
        prop_assert_eq!(texture(&world.objects, FROM).map(|texture| texture.dirty().len()), Ok(0));
    }
}
