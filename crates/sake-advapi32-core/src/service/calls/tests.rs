//! サービスの関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{FromArg as _, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::PointerList;
use sake_winapi::step::{Answer, Halt};

use super::super::FIRST;
use super::*;
use crate::opened::Opened;
use crate::fixture::{NAME, OUT, World, refused};

/// `handle` の引数。
fn given(handle: u32) -> Handle {
    Handle::from_arg(handle)
}

/// `world` を借りて関数を呼ぶ。
fn call<T>(world: &mut World<Services>, run: impl FnOnce(Controlling<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
    let view = world.view();
    run(Controlling { services: view.state, guest: view.guest })
}

/// 開けるアクセスで開いたマネージャー。
fn manager(world: &mut World<Services>) -> u32 {
    call(world, |state| open_sc_manager::<Wide>(state, (Va::new(0), Va::new(0), Number(1)))).expect("開ける");
    // 初めに開いたハンドルは、新しい状態の初めのハンドル。
    let (first, _) = Opened::default().add(FIRST).expect("尽きない");
    assert!(world.state.managers.is_open(first));
    first
}

proptest! {
    #[test]
    fn prop_a_refused_open_gives_no_handle(write in prop_oneof![Just(2_u32), Just(0x4000_0000), Just(0xF_003F)]) {
        let mut world = World::<Services>::new();
        let done = call(&mut world, |state| open_sc_manager::<Ansi>(state, (Va::new(0), Va::new(0), Number(write))));
        prop_assert_eq!(done.expect("止まらない"), Answer::fail(WinError::ACCESS_DENIED, 0));
    }

    #[test]
    fn prop_no_service_is_opened(name in "sake_[a-z]{0,40}", access in any::<u32>()) {
        let mut world = World::<Services>::new();
        let handle = manager(&mut world);
        let at = world.name(&name);
        let done = call(&mut world, |state| open_service::<Wide>(state, (given(handle), at, Number(access))));
        prop_assert_eq!(done.expect("止まらない"), Answer::fail(WinError::SERVICE_DOES_NOT_EXIST, 0));
    }

    #[test]
    fn prop_no_service_is_created(name in "sake_[a-z]{0,40}") {
        let mut world = World::<Services>::new();
        let handle = manager(&mut world);
        let at = world.name(&name);
        let none = Va::new(0);
        let zero = Number(0);
        let create = |manager, service| (given(manager), service, none, zero, zero, zero, zero, Va::new(NAME), none, none, none, none, none);
        let done = call(&mut world, |state| create_service::<Wide>(state, create(handle, at)));
        prop_assert_eq!(done.expect("止まらない"), Answer::fail(WinError::ACCESS_DENIED, 0));
        let done = call(&mut world, |state| create_service::<Wide>(state, create(handle, none)));
        prop_assert_eq!(done.expect("止まらない"), Answer::fail(WinError::INVALID_ADDRESS, 0));
        let done = call(&mut world, |state| create_service::<Wide>(state, create(handle ^ 1, at)));
        prop_assert_eq!(done.expect("止まらない"), Answer::fail(WinError::INVALID_HANDLE, 0));
    }

    #[test]
    fn prop_service_functions_take_no_handle(handle in any::<u32>(), number in any::<u32>()) {
        let mut world = World::<Services>::new();
        let none = Answer::fail(WinError::INVALID_HANDLE, 0);
        let (at, out, n) = (given(handle), Va::new(OUT), Number(number));
        prop_assert_eq!(call(&mut world, |state| query_service_status(state, (at, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| query_service_status_ex(state, (at, n, out, n, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| control_service(state, (at, n, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| delete_service(state, (at,))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| start_service(state, (at, n, PointerList::from_arg(number)))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| close_service_handle(state, (at,))).expect("止まらない"), none);
        let status = call(&mut world, |state| set_service_status(state, (at, out)));
        prop_assert_eq!(refused(&status), handle != 0);
    }

    #[test]
    fn prop_configuration_functions_take_no_handle(handle in any::<u32>(), number in any::<u32>()) {
        let mut world = World::<Services>::new();
        let none = Answer::fail(WinError::INVALID_HANDLE, 0);
        let (at, out, full, n) = (given(handle), Va::new(OUT), Ptr::new(OUT.into()), Number(number));
        prop_assert_eq!(call(&mut world, |state| query_service_config(state, (at, full, n, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| query_service_detail(state, (at, n, full, n, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| change_service_config(state, (at, n, n, n, out, out, out, out, out, out, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| change_service_detail(state, (at, n, full))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| query_service_object_security(state, (at, n, at, n, out))).expect("止まらない"), none);
        prop_assert_eq!(call(&mut world, |state| set_service_object_security(state, (at, n, at))).expect("止まらない"), none);
    }

    #[test]
    fn prop_only_a_manager_has_a_descriptor(revision in any::<u8>()) {
        let mut world = World::<Services>::new();
        let handle = manager(&mut world);
        world.put(NAME, &[revision]);
        let n = Number(4);
        let query = call(&mut world, |state| query_service_object_security(state, (given(handle), n, given(NAME), n, Va::new(OUT))));
        prop_assert_eq!(query.expect("止まらない"), Answer::fail(WinError::ACCESS_DENIED, 0));
        let set = call(&mut world, |state| set_service_object_security(state, (given(handle), n, given(NAME))));
        let error = if revision == 1 { WinError::ACCESS_DENIED } else { WinError::INVALID_PARAMETER };
        prop_assert_eq!(set.expect("止まらない"), Answer::fail(error, 0));
    }

    #[test]
    fn prop_the_dispatcher_needs_a_table(first in any::<u32>()) {
        let mut world = World::<Services>::new();
        world.put(NAME, &first.to_le_bytes());
        let done = call(&mut world, |state| start_service_ctrl_dispatcher(state, (Ptr::new(NAME.into()),)));
        prop_assert_eq!(refused(&done), first == 0);
    }

    #[test]
    fn prop_no_handler_is_registered(service in any::<u32>(), handler in any::<u32>(), dispatched in any::<bool>()) {
        let mut world = World::<Services>::new();
        if dispatched {
            world.state.dispatch();
        }
        let done = call(&mut world, |state| register_service_ctrl_handler(state, (Va::new(service), Ptr::new(handler.into()))));
        if service == 0 || handler == 0 {
            prop_assert!(refused(&done));
        } else {
            let want = if dispatched { Answer::new(0) } else { Answer::fail(WinError::HANDLER_OUTSIDE_SERVICE, 0) };
            prop_assert_eq!(done.expect("止まらない"), want);
        }
    }
}
