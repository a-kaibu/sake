//! ETW の提供者の関数の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_winapi::args::{FromArg as _, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{CodeAt, LargeInteger, TraceHandle};
use sake_winapi::step::Answer;

use super::{
    Providing, event_activity_id_control, event_register, event_set_information, event_write, event_write_ex, event_write_string, event_write_transfer,
};
use crate::etw::Etw;
use crate::fixture::{NAME, OUT, World, refused};

fn call(world: &mut World<Etw>) -> Providing<'_> {
    let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    Providing { etw: &mut world.state, guest: Guest::sole(&mut world.memory), thread }
}

fn registered(world: &mut World<Etw>) -> TraceHandle {
    let args = (Va::new(NAME), CodeAt::from_arg(0), Va::new(0), Va::new(OUT));
    assert_eq!(event_register(call(world), args).unwrap(), Answer::new(0));
    TraceHandle(u64::from(world.word(OUT)) | u64::from(world.word(OUT + 4)) << 32)
}

proptest! {
    #[test]
    fn prop_writes_answer_by_the_handle(count in any::<u32>(), other in any::<u64>()) {
        let mut world = World::<Etw>::new();
        let mine = registered(&mut world);
        let descriptor = Va::new(NAME);
        for handle in [mine, TraceHandle(other)] {
            let expected = Answer::new(if handle == mine { 0 } else { WinError::INVALID_HANDLE.number() });
            let (zero, count) = (Va::new(0), Number(count));
            prop_assert_eq!(event_write(call(&mut world), (handle, descriptor, count, zero)).unwrap(), expected);
            prop_assert_eq!(event_write_transfer(call(&mut world), (handle, descriptor, zero, zero, count, zero)).unwrap(), expected);
            prop_assert_eq!(event_write_ex(call(&mut world), (handle, descriptor, LargeInteger(0), count, zero, zero, count, zero)).unwrap(), expected);
            prop_assert_eq!(event_write_string(call(&mut world), (handle, count, LargeInteger(0), descriptor)).unwrap(), expected);
        }
    }

    #[test]
    fn prop_information_is_checked_before_the_handle(class in 0_u32..12, handle in any::<u64>()) {
        let mut world = World::<Etw>::new();
        let done = event_set_information(call(&mut world), (TraceHandle(handle), Number(class), Va::new(0), Number(0)));
        match class {
            0 => prop_assert_eq!(done.unwrap(), Answer::fail(WinError::INVALID_HANDLE, WinError::INVALID_HANDLE.number())),
            2 | 3 => prop_assert_eq!(done.unwrap(), Answer::new(WinError::INVALID_PARAMETER.number())),
            1 | 4..8 => prop_assert_eq!(done.unwrap(), Answer::new(WinError::NOT_SUPPORTED.number())),
            _ => prop_assert!(refused(&done)),
        }
    }

    #[test]
    fn prop_the_current_activity_is_the_one_put(first in any::<[u8; 16]>(), second in any::<[u8; 16]>()) {
        let mut world = World::<Etw>::new();
        let control = |world: &mut World<Etw>, code: u32| event_activity_id_control(call(world), (Number(code), Va::new(NAME))).unwrap();
        world.put(NAME, &first);
        control(&mut world, 2);
        world.put(NAME, &second);
        control(&mut world, 4);
        prop_assert_eq!(world.bytes(NAME, 16), first.to_vec());
        control(&mut world, 5);
        prop_assert_eq!(world.bytes(NAME, 16), second.to_vec());
        control(&mut world, 1);
        let created = world.bytes(NAME, 16);
        prop_assert!(created != first.to_vec() && created != second.to_vec());
    }
}
