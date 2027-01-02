//! 列挙と装置の情報。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_user32_core::pointer::Travel;
use sake_winapi::args::{ComObject, Flags, Param, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation as _, Step};

use super::super::enumerate::{Devices, Enumerate, Listing, Objects, get_device_info, get_object_info};
use super::{FakeDesk, OUT, THIS, World, value};
use crate::device::{DI_OK, DIERR_INVALIDPARAM};
use crate::handlers::Desks;
use crate::object::{Edition, Face, Gear, Kind};

/// 借りるたびの [`FakeDesk`]。
struct FakeDesks;

impl Desks for FakeDesks {
    type Desk<'a> = &'a mut FakeDesk;
}

/// IDirectInput8 の面を持つ世界。
fn input() -> World {
    let mut world = World::new(Gear::Keyboard);
    world.objects.insert(Face::Ansi, 0x800, Kind::Input(Edition::Eight));
    world
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn the_devices_are_listed_in_order(context: u32) {
        let mut world = input();
        let args = (ComObject(0x800), ValueType(0), Va::new(9), Param(context), Flags(0));
        let first = Enumerate::<FakeDesks, Devices>::start(world.view(), args);
        let quiet = matches!(first, Ok(Step::Ask(Listing::Error(_), _)));
        prop_assert!(quiet);
        let Ok(Step::Ask(_, series)) = Enumerate::<FakeDesks, Devices>::start(world.view(), args) else { return Err(TestCaseError::fail("列挙が始まらない")) };
        let next = Enumerate::<FakeDesks, Devices>::resume(world.view(), series, 0);
        let called = matches!(next, Ok(Step::Ask(Listing::Call { callback: 9, context: held, .. }, _)) if held == context);
        prop_assert!(called);
    }

    #[test]
    fn the_objects_are_listed(flags in 0_u32..1, context: u32) {
        let mut world = World::new(Gear::Mouse(Travel::default()));
        let args = (THIS, Va::new(9), Param(context), Flags(flags));
        let Ok(Step::Ask(Listing::Call { block, .. }, series)) = Enumerate::<FakeDesks, Objects>::start(world.view(), args) else { return Err(TestCaseError::fail("列挙が始まらない")) };
        prop_assert!(!block.is_empty());
        let stopped = Enumerate::<FakeDesks, Objects>::resume(world.view(), series, 0);
        let stopped = matches!(stopped, Ok(Step::Done(answer)) if answer.value == DI_OK);
        prop_assert!(stopped);
        let none = Enumerate::<FakeDesks, Objects>::start(world.view(), (THIS, Va::new(0), Param(context), Flags(flags)));
        let none = matches!(none, Ok(Step::Done(answer)) if answer.value == DIERR_INVALIDPARAM);
        prop_assert!(none);
    }

    #[test]
    fn the_device_info_fills_the_asked_size(size in 0_u32..0x300) {
        let mut world = World::new(Gear::Keyboard);
        world.put(OUT, size);
        let answer = value(get_device_info(world.view(), (THIS, Va::new(OUT))));
        prop_assert_eq!(answer == DI_OK, sake_input_core::dinput::objects::instance_size(size, Encoding::Ansi));
    }

    #[test]
    fn an_object_is_found_by_offset(object in 0_u32..4) {
        let mut world = World::new(Gear::Mouse(Travel::default()));
        world.put(OUT, 0x13C);
        // DIPH_BYID (2) でない指し方は、据えた形式が無ければ見つからない。
        let answer = value(get_object_info(world.view(), (THIS, Va::new(OUT), ValueType(object), ValueType(1))));
        prop_assert_ne!(answer, DI_OK);
    }
}
