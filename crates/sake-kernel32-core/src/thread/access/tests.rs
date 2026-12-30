//! ハンドルの権利と指すスレッドの性質。

use proptest::prelude::*;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;

use super::{Asking, CURRENT_PROCESS, CURRENT_THREAD, Held, own_access, thread_id};
use crate::handles::{Object, ThreadRef};

proptest! {
    #[test]
    fn a_handle_answers_its_rights(value in 4_u32..0x1000, access in any::<u32>()) {
        let handle = Handle(value);
        prop_assert_eq!(own_access(CURRENT_PROCESS, None), Ok(Ok(Held(u32::MAX))));
        prop_assert_eq!(own_access(handle, Some(Object::Process(access))), Ok(Ok(Held(access))));
        prop_assert_eq!(own_access(handle, None), Ok(Err(WinError::INVALID_HANDLE)));
        let station = own_access(handle, Some(Object::Station));
        prop_assert!(station.is_err());
    }

    #[test]
    fn a_thread_handle_names_its_thread(caller in any::<u32>(), id in any::<u32>(), access in any::<u32>(), right in 1_u32..) {
        let thread = Some(Object::Thread(ThreadRef { id, access }));
        let expected = if access & right == 0 { Err(WinError::ACCESS_DENIED) } else { Ok(id) };
        prop_assert_eq!(thread_id(Handle(4), thread, Asking { caller, right }), Ok(expected));
        prop_assert_eq!(thread_id(CURRENT_THREAD, None, Asking { caller, right }), Ok(Ok(caller)));
        prop_assert_eq!(thread_id(Handle(4), None, Asking { caller, right }), Ok(Err(WinError::INVALID_HANDLE)));
    }
}
