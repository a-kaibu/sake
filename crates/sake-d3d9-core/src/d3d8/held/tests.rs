//! 参照を増やす方法と装置の問い合わせを、装置一つの表で動かす。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::Va;

use super::*;
use crate::common::lives::{Refused, Remains};
use crate::common::table::Object;
use crate::d3d8::adapter::tests::TABLES;
use crate::d3d8::bound::tests::lent;
use crate::d3d8::fixed::tests::{AT, CREATION, DEPTH, DEVICE, FACTORY, TARGET, Thing, World, invalid, ok};

impl Counting<Vec<u8>> for Thing {
    fn part_of(&self) -> Option<u32> {
        None
    }

    fn remains(self, _: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        Ok(Remains::nothing())
    }
}

/// 装置と、描く先と、深度の面と、IDirect3D8 の世界。
fn world() -> World {
    let mut world = World::new();
    for held in [DEPTH, FACTORY] {
        world.objects.insert(held, Object::new(1, None, Thing::Other));
    }
    world
}

/// 問い合わせの借りる形。
fn asked(world: &mut World, shown: [u32; 4]) -> Queried<'_, Thing> {
    let lent = world.lent();
    Queried { objects: lent.objects, tables: &TABLES, shown, guest: lent.guest }
}

/// `at` の参照の数。
fn refs(world: &World, at: u32) -> Option<u32> {
    world.objects.get(&at).map(|object| object.refs)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_held_object_is_counted(times in 1u32..5) {
        let mut world = world();
        for time in 1..=times {
            let added = time.wrapping_add(1);
            prop_assert_eq!(add_ref(lent(&mut world), (DEVICE,)), Ok(Answer::new(added)));
            for (got, held) in [(get_direct3d(lent(&mut world), (DEVICE, Va::new(AT))), FACTORY), (get_render_target(lent(&mut world), (DEVICE, Va::new(AT))), TARGET), (get_depth_stencil_surface(lent(&mut world), (DEVICE, Va::new(AT))), DEPTH)] {
                prop_assert_eq!(got, ok());
                prop_assert_eq!(refs(&world, held), Some(added));
            }
        }
        prop_assert_eq!(get_direct3d(lent(&mut world), (DEVICE, Va::new(0))), invalid());
        prop_assert_eq!(add_ref(lent(&mut world), (ComObject(99),)), Err(refused(D3d8Case::NotDirect3dObject)));
    }

    #[test]
    fn a_bound_object_is_counted(stage in 0u32..10, stream in 0u32..20) {
        let mut world = world();
        let got = get_texture(lent(&mut world), (DEVICE, Index(stage), Va::new(AT)));
        prop_assert_eq!(got, if stage < STAGE_COUNT { ok() } else { Err(refused(D3d8Case::StateNumber)) });
        let got = get_stream_source(lent(&mut world), (DEVICE, Index(stream), Va::new(AT), Va::new(AT.wrapping_add(4))));
        prop_assert_eq!(got, if stream < STREAMS { ok() } else { Err(refused(D3d8Case::StateNumber)) });
        prop_assert_eq!(get_indices(lent(&mut world), (DEVICE, Va::new(AT), Va::new(AT.wrapping_add(4)))), ok());
        let written: [u32; 2] = world.read(AT);
        prop_assert_eq!(written, [0, 0]);
    }

    #[test]
    fn numbers_stay_below_the_count(index in any::<u32>(), count in any::<u32>()) {
        prop_assert_eq!(within(Index(index), count), index < count);
    }

    #[test]
    fn a_scene_begins_once(begins in 2u32..5) {
        let mut world = world();
        prop_assert_eq!(end_scene(lent(&mut world), (DEVICE,)), invalid());
        prop_assert_eq!(begin_scene(lent(&mut world), (DEVICE,)), ok());
        for _ in 1..begins {
            prop_assert_eq!(begin_scene(lent(&mut world), (DEVICE,)), invalid());
        }
        prop_assert_eq!(end_scene(lent(&mut world), (DEVICE,)), ok());
    }

    #[test]
    fn the_creation_comes_back(shown in any::<[u32; 4]>()) {
        let mut world = world();
        prop_assert_eq!(get_creation_parameters(asked(&mut world, shown), (DEVICE, Va::new(AT))), ok());
        let written: [u32; 4] = world.read(AT);
        prop_assert_eq!(written, CREATION);
        prop_assert_eq!(get_display_mode(asked(&mut world, shown), (DEVICE, Va::new(AT))), ok());
        let written: [u32; 4] = world.read(AT);
        prop_assert_eq!(written, shown);
        let caps = TABLES.device_caps(DeviceType(CREATION[1]), CREATION[3]);
        let got = get_device_caps(asked(&mut world, shown), (DEVICE, Va::new(AT)));
        prop_assert_eq!(got, if caps.is_some() { ok() } else { Err(refused(D3d8Case::DeviceBehavior)) });
    }
}
