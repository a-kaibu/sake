//! テクスチャの段への方法の性質。

use proptest::prelude::*;
use sake_winapi::guest::Va;

use super::*;
use crate::d3d9::image::POOL_MANAGED;
use crate::d3d9::object::Kind;
use crate::d3d9::world::{AT, NOWHERE, World, guest_texture};

const TEXTURE: u32 = 20;
const MADE: u32 = 30;

fn world(form: Form) -> World {
    World::with([(TEXTURE, guest_texture(form, POOL_MANAGED, 0, 0x3000))])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_texture_tells_its_form(form in prop_oneof![Just(Form::Flat), Just(Form::Cube), Just(Form::Volume)]) {
        let mut world = world(form);
        let wanted = match form {
            Form::Flat => TYPE_TEXTURE,
            Form::Cube => TYPE_CUBE,
            Form::Volume => TYPE_VOLUME,
        };
        prop_assert_eq!(texture_type(world.lent(), (ComObject(TEXTURE),)), Ok(Answer::new(wanted)));
        prop_assert_eq!(get_level_count(world.lent(), (ComObject(TEXTURE),)), Ok(Answer::new(1)));
    }

    #[test]
    fn a_level_describes_itself(form in prop_oneof![Just(Form::Flat), Just(Form::Volume)], level in 0u32..2) {
        let mut world = world(form);
        let done = get_level_desc(world.lent(), (ComObject(TEXTURE), Index(level), Va::new(AT)));
        prop_assert_eq!(done, Ok(Answer::new(if level == 0 { D3D_OK } else { INVALIDCALL })));
        prop_assert_eq!(world.word(AT) != 0, level == 0);
        prop_assert!(level != 0 || matches!(get_level_desc(world.lent(), (ComObject(TEXTURE), Index(0), Va::new(NOWHERE))), Err(Halt::Fault(_))));
    }

    #[test]
    fn a_level_is_made_once(form in prop_oneof![Just(Form::Flat), Just(Form::Cube), Just(Form::Volume)], level in 0u32..2) {
        let mut world = world(form);
        world.put(AT, &[9]);
        let args = (ComObject(TEXTURE), Index(level), Va::new(AT));
        let step = Levelled::<SurfaceLevel>::start(world.lent(), args);
        if level != 0 {
            prop_assert!(matches!(step, Ok(Step::Done(found)) if found == Answer::new(INVALIDCALL)));
            prop_assert_eq!(world.word(AT), 0);
        } else {
            let Ok(Step::Ask(NewImplied(kind), next)) = step else {
                return Err(TestCaseError::fail("作る頼みが要る"));
            };
            prop_assert_eq!(matches!(kind, Kind::Volume(_)), form == Form::Volume);
            world.add(MADE, kind);
            world.objects.get_mut(&MADE).expect("足した物").refs = 0;
            let done = Levelled::<SurfaceLevel>::resume(world.lent(), next, MADE);
            prop_assert!(matches!(done, Ok(Step::Done(found)) if found == Answer::new(D3D_OK)));
            prop_assert_eq!(world.word(AT), MADE);
            let again = if form == Form::Volume { Levelled::<VolumeSlice>::start(world.lent(), args) } else { Levelled::<CubeSurface>::start(world.lent(), (ComObject(TEXTURE), ValueType(0), Index(0), Va::new(AT))) };
            prop_assert!(matches!(again, Ok(Step::Done(found)) if found == Answer::new(D3D_OK)));
            prop_assert_eq!(world.word(AT), MADE);
        }
    }
}
