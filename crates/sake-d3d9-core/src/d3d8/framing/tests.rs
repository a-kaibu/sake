//! 装置を作る・作り直す方法を、窓一つの世界で、頼みに本体の代わりに答えて動かす。

mod world;

use proptest::prelude::*;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use self::world::{AT, FULL, OUT, STYLE, WINDOW};
pub(crate) use self::world::{FACTORY, Kind, WINDOWED, World};
use super::*;
use crate::common::D3D_OK;
use crate::d3d8::chain::{Chained as _, DEVICELOST};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_window_device_is_opened_furnished_and_written(width in prop_oneof![Just(0u32), 1u32..500], processing in prop_oneof![Just(0x20u32), Just(0x40)], preserve in any::<bool>()) {
        let mut world = World::new();
        let mut words = WINDOWED;
        words[0] = width;
        let flags = processing | if preserve { 2 } else { 0 };
        prop_assert_eq!(world.create(words, 0, flags), Ok(Answer::fail(WinError::ACCESS_DENIED, D3D_OK)));
        let made = world.made();
        prop_assert_eq!(world.single, u32::from(!preserve));
        prop_assert_eq!(world.word(AT.saturating_add(12)), 1);
        let device = world.equipped(made);
        prop_assert_eq!((device.factory, device.creation, device.chain.window), (FACTORY, [0, 1, WINDOW, flags], WINDOW));
        prop_assert_eq!((device.chain.backs.first(), device.auto_depth), (Some(&device.target), device.depth));
        let shaped = matches!(world.objects.get(&device.target).map(|object| &object.kind), Some(Kind::Surface(shape)) if (shape.width, shape.height) == (if width == 0 { 320 } else { width }, 240));
        prop_assert!(shaped);
        prop_assert!(world.calls.is_empty());
    }

    #[test]
    fn refusals_write_null(adapter in 1u32..4) {
        let mut world = World::new();
        prop_assert_eq!(world.create(WINDOWED, adapter, 0x40), Ok(Answer::new(INVALIDCALL)));
        prop_assert_eq!(world.made(), 0);
        prop_assert_eq!(world.create(WINDOWED, 0, 0x240), Err(Halt::Refused(D3d8Case::DeviceBehavior.into())));
    }

    #[test]
    fn a_full_screen_device_switches_the_screen_and_back(flags in prop_oneof![Just(0x20u32), Just(0x40)]) {
        let mut world = World::new();
        prop_assert_eq!(world.create(FULL, 0, flags), Ok(Answer::fail(WinError::SUCCESS, D3D_OK)));
        let made = world.made();
        prop_assert_eq!(&world.calls, &[ScreenCall::Mode { width: 640, height: 480 }, ScreenCall::Cover { window: WINDOW }]);
        prop_assert_eq!(world.full.get(&made).map(|full| (full.window, full.style, full.ex_style, full.home)), Some((WINDOW, STYLE, 0x100, [1024, 768])));
        world.calls.clear();
        prop_assert_eq!(world.reset(made, WINDOWED), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(&world.calls, &[ScreenCall::Uncover { window: WINDOW, style: STYLE, ex_style: 0x100 }, ScreenCall::Mode { width: 1024, height: 768 }]);
        prop_assert!(world.full.is_empty());
    }

    #[test]
    fn a_reset_with_held_resources_loses_the_device(refs in 1u32..4) {
        let mut world = World::new();
        world.create(WINDOWED, 0, 0x40).expect("装置");
        let device = world.made();
        let held = world.insert(refs, Some(device), Kind::Resource);
        let before = world.equipped(device).chain.backs.clone();
        prop_assert_eq!(world.reset(device, WINDOWED), Ok(Answer::new(DEVICELOST)));
        prop_assert!(world.equipped(device).lost);
        world.objects.remove(&held);
        prop_assert_eq!(world.reset(device, WINDOWED), Ok(Answer::new(D3D_OK)));
        let after = world.equipped(device);
        prop_assert!(!after.lost && after.chain.backs != before);
        prop_assert!(before.iter().all(|surface| !world.objects.contains_key(surface)));
    }

    #[test]
    fn an_additional_chain_is_linked(count in 1u32..=3) {
        let mut world = World::new();
        world.create(WINDOWED, 0, 0x40).expect("装置");
        let device = world.made();
        let mut words = WINDOWED;
        (words[3], words[8]) = (count, 0);
        world.put(AT, &words);
        let done = world.run::<CreateSwapChain<Kind>>((ComObject(device), Va::new(AT), Va::new(OUT)));
        prop_assert_eq!(done, Ok(Answer::new(D3D_OK)));
        let made = world.made();
        let backs = world.objects.get(&made).and_then(|object| object.kind.swap_chain()).map(|chain| chain.backs.len());
        prop_assert_eq!(backs, usize::try_from(count).ok());
    }
}
