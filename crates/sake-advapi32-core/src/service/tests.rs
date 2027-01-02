//! 規則と、Windows で測った値や一つずつ数える方法との比べ。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::{Services, database_error, denial, open_error, reads_descriptor};
use crate::cases::ServiceCase;

/// 昇格していない利用者で測った、求めたアクセスと失敗の番号。
#[test]
fn recorded_accesses_are_granted_as_windows_does() {
    let granted = [0, 1, 4, 0x10, 0x2_0000, 0x8000_0000, 0x0200_0000];
    let denied = [2, 8, 0x20, 0x1_0000, 0x4_0000, 0xF_003F, 0x4000_0000, 0x2000_0000, 0x1000_0000, 0x40];
    for access in granted {
        assert_eq!(denial(access), Ok(None), "{access:#x}");
    }
    for access in denied {
        assert_eq!(denial(access), Ok(Some(WinError::ACCESS_DENIED)), "{access:#x}");
    }
    assert_eq!(denial(0x0100_0000), Ok(Some(WinError::PRIVILEGE_NOT_HELD)));
}

proptest! {
    /// 特殊なアクセスは、ビットを一つずつ見て全部が与える集まりにあれば与える。
    #[test]
    fn prop_access_is_granted_inside_the_users_rights(bits in proptest::collection::btree_set(0_u32..24, 0..5)) {
        let access = bits.iter().fold(0, |mask, bit| mask | (1_u32 << bit));
        let inside = bits.iter().all(|bit| [0, 2, 4, 17].contains(bit));
        prop_assert_eq!(denial(access), Ok((!inside).then_some(WinError::ACCESS_DENIED)));
    }

    #[test]
    fn prop_only_read_control_reads_the_descriptor(bits in proptest::collection::btree_set(0_u32..24, 0..5)) {
        let access = bits.iter().fold(0, |mask, bit| mask | (1_u32 << bit));
        prop_assert_eq!(reads_descriptor(access), bits.contains(&17));
    }

    #[test]
    fn prop_only_the_two_databases_are_known(name in "[a-zA-Z]{0,16}") {
        let want = match name.to_ascii_lowercase().as_str() {
            "servicesactive" => None,
            "servicesfailed" => Some(WinError::DATABASE_DOES_NOT_EXIST),
            _ => Some(WinError::INVALID_NAME),
        };
        prop_assert_eq!(database_error(name.as_bytes()), want);
    }

    #[test]
    fn prop_an_unknown_service_does_not_exist(name in "sake_[a-z /\\\\]{0,300}") {
        let want = if name.contains(['/', '\\']) {
            WinError::INVALID_NAME
        } else if name.len() > 256 {
            WinError::BAD_STUB_DATA
        } else {
            WinError::SERVICE_DOES_NOT_EXIST
        };
        prop_assert_eq!(open_error(name.as_bytes(), Some(name.len())), Ok(want));
    }

    #[test]
    fn prop_no_handler_is_registered(dispatched in any::<bool>()) {
        let mut services = Services::default();
        if dispatched {
            services.dispatch();
        }
        let want = if dispatched { Answer::new(0) } else { Answer::fail(WinError::HANDLER_OUTSIDE_SERVICE, 0) };
        prop_assert_eq!(services.refuse_handler(), want);
    }

    #[test]
    fn prop_only_the_first_dispatcher_tries_to_connect(again in 1_usize..5) {
        let mut services = Services::default();
        prop_assert_eq!(services.dispatch(), Answer::fail(WinError::FAILED_SERVICE_CONTROLLER_CONNECT, 0));
        for _ in 0..again {
            prop_assert_eq!(services.dispatch(), Answer::fail(WinError::SERVICE_ALREADY_RUNNING, 0));
        }
    }
}

#[test]
fn a_builtin_service_is_refused_by_name() {
    assert_eq!(open_error(b"EventLog", Some(8)), Err(ServiceCase::Builtin));
}
