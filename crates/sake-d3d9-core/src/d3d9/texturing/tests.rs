//! テクスチャを作る判断の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::adapter::tests::TABLES;
use crate::d3d9::world::{AT, DEVICE, NOWHERE, World};

fn request(form: Form, edge: u32, levels: u32, usage: u32, pool: u32) -> Request {
    let depth = if form == Form::Volume { edge } else { 1 };
    Request { form, shape: Shape { format: A8R8G8B8, usage, pool, width: edge, height: edge, depth }, levels }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn refused_requests_have_no_levels(edge in prop_oneof![Just(0u32), Just(LARGEST + 1), 1u32..64], levels in 0u32..9) {
        let most = full_chain(Size { width: edge, height: edge });
        let found = planned(&TABLES, request(Form::Flat, edge, levels, 0, POOL_MANAGED));
        let accepted = (1..=LARGEST).contains(&edge) && levels <= most;
        prop_assert_eq!(found.map(|shapes| shapes.is_some()), Ok(accepted));
        prop_assert_eq!(planned(&TABLES, request(Form::Flat, 4, 0, USAGE_DYNAMIC, POOL_MANAGED)), Ok(None));
        prop_assert_eq!(planned(&TABLES, request(Form::Flat, 4, 0, 8, POOL_DEFAULT)), Err(refused(D3d9Case::TextureUsage)));
    }

    #[test]
    fn levels_halve_down_to_one(power in 0u32..8, levels in 0u32..3) {
        let edge = 1u32 << power;
        let chain = power.saturating_add(1);
        let found = planned(&TABLES, request(Form::Cube, edge, levels.min(chain), 0, POOL_MANAGED));
        let shapes = found.ok().flatten().expect("受ける求め");
        let count = if levels.min(chain) == 0 { chain } else { levels.min(chain) };
        prop_assert_eq!(shapes.len(), usize::try_from(count).expect("小さい数"));
        for (level, shape) in (0u32..).zip(&shapes) {
            prop_assert_eq!(shape.width, level_size(edge, Mip(level)));
        }
    }

    #[test]
    fn only_lockable_textures_take_guest_memory(pool in prop_oneof![Just(POOL_DEFAULT), Just(POOL_MANAGED)], form in prop_oneof![Just(Form::Flat), Just(Form::Cube), Just(Form::Volume)], power in 0u32..5) {
        let shapes = planned(&TABLES, request(form, 1u32 << power, 0, 0, pool)).ok().flatten().expect("受ける求め");
        let layout = room(form, &shapes).expect("小さいテクスチャ");
        let lockable = form == Form::Volume || pool == POOL_MANAGED;
        prop_assert_eq!(layout.is_some(), lockable);
        let count = shapes.len().saturating_mul(usize::try_from(form.faces()).expect("小さい数"));
        let made = images(form, &shapes, layout.as_ref().map(|layout| (Va::new(0x1000), layout))).expect("扱える大きさ");
        prop_assert_eq!(made.len(), count);
        prop_assert!(made.iter().all(|image| image.memory().is_some() == lockable));
    }

    #[test]
    fn a_texture_is_made_only_when_it_can_be(edge in 0u32..5, shared in 0u32..2) {
        let mut world = World::with([]);
        let out = Va::new(AT);
        let args = (ComObject(DEVICE), Number(edge), Number(edge), Number(1), Flags(0), D3dFormat(A8R8G8B8), D3dPool(POOL_MANAGED), out, Va::new(shared));
        world.put(AT, &[9]);
        let step = Textured::<FlatTexture>::start(Planning { calling: world.lent(), tables: &TABLES }, args);
        if shared != 0 {
            prop_assert!(matches!(step, Err(found) if found == refused(D3d9Case::SharedHandle)));
        } else if edge == 0 {
            prop_assert!(matches!(step, Ok(Step::Done(found)) if found == Answer::new(INVALIDCALL)));
            prop_assert_eq!(world.word(AT), 0);
        } else {
            let Ok(Step::Ask(child, next)) = step else {
                return Err(TestCaseError::fail("作る頼みが要る"));
            };
            prop_assert_eq!(child.device, DEVICE);
            let done = Textured::<FlatTexture>::resume(Planning { calling: world.lent(), tables: &TABLES }, next, 0x1234);
            prop_assert!(matches!(done, Ok(Step::Done(found)) if found == Answer::new(D3D_OK)));
            prop_assert_eq!(world.word(AT), 0x1234);
        }
        let unwritable = Textured::<CubeTexture>::start(Planning { calling: world.lent(), tables: &TABLES }, (ComObject(DEVICE), Number(0), Number(1), Flags(0), D3dFormat(A8R8G8B8), D3dPool(POOL_MANAGED), Va::new(NOWHERE), Va::new(0)));
        prop_assert!(matches!(unwritable, Err(found) if found == refused(D3d9Case::UnwritableOut)));
        let volume = VolumeTexture::request((ComObject(DEVICE), Number(4), Number(2), Number(edge), Number(0), Flags(0), D3dFormat(A8R8G8B8), D3dPool(0), out, Va::new(0)));
        prop_assert_eq!((volume.1.form, volume.1.shape.depth), (Form::Volume, edge));
    }
}
