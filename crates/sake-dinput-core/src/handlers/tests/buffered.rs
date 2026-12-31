//! 緩衝の読み取り、プロパティ、通知。

use kome::{InstanceId, ObjectId};
use proptest::prelude::*;
use sake_winapi::args::{ComObject, DataLength, Flags, Handle};
use sake_winapi::guest::Va;
use sake_winapi::step::{Operation as _, Step};

use super::super::data::get_device_data;
use super::super::holding::acquire;
use super::super::notice::{Refs, SetEventNotification};
use super::super::property::{get_property, set_property};
use super::super::Desks;
use super::{FakeDesk, OUT, THIS, World, value};
use crate::device::{DI_OK, DIERR_HASEVENT, E_HANDLE};
use crate::object::Gear;
use sake_input_core::dinput::layout::Layout;
use sake_input_core::dinput::queue::DI_BUFFEROVERFLOW;
use sake_user32_core::pointer::Travel;

/// 借りるたびの [`FakeDesk`]。
struct FakeDesks;

impl Desks for FakeDesks {
    type Desk<'a> = &'a mut FakeDesk;
}

/// プロパティの番号 DIPROP_BUFFERSIZE。
const BUFFER_SIZE: Va = Va::new(1);

/// DIPROPDWORD (dwSize 20、dwHeaderSize 16、dwHow DIPH_DEVICE)。
fn property(world: &mut World, value: u32) {
    for (at, word) in [(0_u32, 20_u32), (4, 16), (8, 0), (12, 0), (16, value)] {
        world.put(OUT.wrapping_add(at), word);
    }
}

/// 出力の語。
fn word(world: &World, at: u32) -> u32 {
    u32::from_le_bytes(core::array::from_fn(|byte| *world.memory.get(&at.wrapping_add(u32::try_from(byte).unwrap())).unwrap()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn buffered_events_are_counted(size in 2_u32..16, queued in 0_u32..6, want in 0_u32..6, peek: bool) {
        let mut world = World::new(Gear::Mouse(Travel::default()));
        property(&mut world, size);
        prop_assert_eq!(value(set_property(world.view(), (THIS, BUFFER_SIZE, Va::new(OUT)))), DI_OK);
        world.keep(Layout::Mouse);
        prop_assert_eq!(value(acquire(world.view(), (THIS,))), DI_OK);
        world.desk.queued = queued;
        let count = OUT.wrapping_add(0x200);
        world.put(count, want);
        let data = Va::new(OUT.wrapping_add(0x100));
        let answer = value(get_device_data(world.view(), (THIS, DataLength(20), data, Va::new(count), Flags(u32::from(peek)))));
        prop_assert_eq!(answer, if queued > want { DI_BUFFEROVERFLOW } else { DI_OK });
        prop_assert_eq!(word(&world, count), queued.min(want));
    }

    #[test]
    fn properties_read_back(size in 0_u32..0x1000) {
        let mut world = World::new(Gear::Keyboard);
        property(&mut world, size);
        prop_assert_eq!(value(set_property(world.view(), (THIS, BUFFER_SIZE, Va::new(OUT)))), DI_OK);
        world.put(OUT.wrapping_add(16), 0);
        prop_assert_eq!(value(get_property(world.view(), (THIS, BUFFER_SIZE, Va::new(OUT)))), DI_OK);
        prop_assert_eq!(word(&world, OUT.wrapping_add(16)), size);
    }

    #[test]
    fn an_event_is_held_while_it_is_set(again: bool) {
        let mut world = World::new(Gear::Keyboard);
        let event = ObjectId::saved(7, core::num::NonZeroU32::MIN, InstanceId::new(1));
        let set = SetEventNotification::<FakeDesks>::start(world.view(), (ComObject(THIS.0), Handle(4)));
        let retained = matches!(set, Ok(Step::Ask(Refs::Retain(held), _)) if held == event);
        prop_assert!(retained);
        // 据えてあれば、別のイベントは据えられない。外すと参照を放す。
        let next = Handle(if again { 4 } else { 0 });
        let next = SetEventNotification::<FakeDesks>::start(world.view(), (THIS, next));
        let changed = match next {
            Ok(Step::Done(answer)) => again && answer.value == DIERR_HASEVENT,
            Ok(Step::Ask(Refs::Release(held), _)) => !again && held == event,
            _ => false,
        };
        prop_assert!(changed);
        let refused = SetEventNotification::<FakeDesks>::start(world.view(), (THIS, Handle(9)));
        let refused = matches!(refused, Ok(Step::Done(answer)) if answer.value == E_HANDLE);
        prop_assert!(refused);
    }
}
