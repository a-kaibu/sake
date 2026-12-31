use proptest::prelude::*;
use sake_winapi::alloc::SoleHeap;
use sake_winapi::args::{AccessMask, Handle, Number, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Ptr, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt};

use super::{ACCESS_DENIED, Policy, SUCCESS, lsa_add_account_rights, lsa_close, lsa_open_policy};
use crate::lsa::call::INVALID_HANDLE;
use crate::lsa::{Asked, Policies, asked};

proptest! {
    /// 開けたハンドルだけが一度閉じられ、開いている間も権利は足せない。
    #[test]
    fn an_open_policy_is_closed_once(access in prop_oneof![Just(1u32), Just(0x800), Just(0x810), any::<u32>()], elevated: bool) {
        let null = Ptr::new(0);
        let out = Va::new(0x100);
        let mut heap = SoleHeap::new();
        let mut policies = Policies::default();
        let done = lsa_open_policy(Policy { guest: heap.guest(), policies: &mut policies, elevated }, (null, null, AccessMask(access), HandleOut::narrow(out)));
        let [handle] = heap.guest().words(out).unwrap();
        let expected = match asked(access, elevated) {
            Asked::Granted => SUCCESS,
            Asked::Denied => ACCESS_DENIED,
            Asked::Unmeasured => {
                prop_assert_eq!((matches!(done, Err(Halt::Refused(_))), handle), (true, 0xCCCC_CCCC));
                return Ok(());
            }
        };
        prop_assert_eq!(done, Ok(Answer::fail(WinError::SUCCESS, expected)));
        let open = expected == SUCCESS;
        prop_assert_eq!(policies.holds(handle), open);
        let added = lsa_add_account_rights(Policy { guest: heap.guest(), policies: &mut policies, elevated }, (Handle(handle), Psid(0), null, Number(0)));
        if open && elevated {
            prop_assert!(matches!(added, Err(Halt::Refused(_))));
        } else {
            prop_assert_eq!(added, Ok(Answer::new(if open { ACCESS_DENIED } else { INVALID_HANDLE })));
        }
        for open in [open, false] {
            let closed = lsa_close(Policy { guest: heap.guest(), policies: &mut policies, elevated }, (Handle(handle),));
            prop_assert_eq!(closed, Ok(Answer::new(if open { SUCCESS } else { INVALID_HANDLE })));
        }
    }
}
