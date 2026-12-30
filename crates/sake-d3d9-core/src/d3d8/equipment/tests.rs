//! 装置の面の並びと、据えることと外すことの性質。

use proptest::prelude::*;

use super::*;
use crate::d3d8::framing::tests::{Kind, WINDOWED, World};
use crate::d3d8::settle::tests::words;
use crate::d3d8::settle::{Purpose, Verdict, settle};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_new_device_has_only_its_origin(factory in any::<u32>(), creation in any::<[u32; 4]>()) {
        let device = Device::of(factory, creation);
        prop_assert_eq!((device.factory, device.creation), (factory, creation));
        prop_assert!(device.chain.backs.is_empty() && device.depth.is_none() && !device.lost && !device.drawing);
    }

    #[test]
    fn a_layout_holds_the_surfaces_that_were_asked_for(words in words(), client in (0u32..3, 0u32..3)) {
        let Ok(Verdict::Accepted(frame)) = settle(&crate::d3d8::adapter::tests::TABLES, words, Purpose::Device) else {
            return Ok(());
        };
        let client = Size { width: client.0.saturating_mul(100), height: client.1.saturating_mul(100) };
        let empty = (frame.width == 0 && client.width == 0) || (frame.height == 0 && client.height == 0);
        let Some(made) = layout(frame, client) else {
            prop_assert!(empty);
            return Ok(());
        };
        prop_assert!(!empty);
        let expected = frame.count.saturating_add(u32::from(frame.swap == FLIP)).saturating_add(u32::from(frame.depth.is_some()));
        prop_assert_eq!(u32::try_from(made.surfaces.len()).ok(), Some(expected));
        let addresses: Vec<u32> = (1..).take(made.surfaces.len()).collect();
        let surfaces = made.assemble(&addresses, frame).expect("面の数だけの番地");
        let mut order: Vec<u32> = surfaces.chain.surfaces().collect();
        order.extend(surfaces.depth);
        prop_assert_eq!(order, addresses);
        prop_assert_eq!(made.assemble(&[], frame), None);
    }

    #[test]
    fn stripping_returns_the_pins(flags in prop_oneof![Just(0x20u32), Just(0x40)]) {
        let mut world = World::new();
        world.create(WINDOWED, 0, flags).expect("装置");
        let device = world.made();
        let surfaces: Vec<u32> = equipment(&mut world.objects, device).expect("装置").chain.backs.clone();
        let (_, _) = strip(&mut world.objects, device).expect("外せる");
        prop_assert!(equipment(&mut world.objects, device).expect("装置").chain.backs.is_empty());
        prop_assert!(surfaces.iter().all(|surface| !world.objects.contains_key(surface)));
        prop_assert!(equipment(&mut world.objects, u32::MAX).is_err());
    }

    #[test]
    fn furnishing_sets_the_first_back_and_the_depth(flags in prop_oneof![Just(0x20u32), Just(0x40)], size in (1u32..100, 1u32..100)) {
        let mut world = World::new();
        world.create(WINDOWED, 0, flags).expect("装置");
        let device = world.made();
        let (kept, _) = strip(&mut world.objects, device).expect("外せる");
        let back = world.insert(0, Some(device), Kind::Resource);
        let depth = world.insert(0, Some(device), Kind::Resource);
        for surface in [back, depth] {
            pin(&mut world.objects, surface).expect("今作った面");
        }
        let chain = Chain { backs: vec![back], window: 0, swap: 1, front: 0 };
        let size = Size { width: size.0, height: size.1 };
        prop_assert_eq!(furnish(&mut world.objects, device, Surfaces { chain, depth: Some(depth) }, size, kept), Ok(()));
        let furnished = equipment(&mut world.objects, device).expect("装置");
        prop_assert_eq!((furnished.target, furnished.depth, furnished.auto_depth), (back, Some(depth), Some(depth)));
    }
}
