//! 登録と特性の性質。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;
use sake_winapi::error::WinError;

use super::{Etw, Traits};

proptest! {
    #[test]
    fn prop_handles_are_distinct_until_unregistered(count in 1_usize..20) {
        let mut etw = Etw::default();
        let mut handles = Vec::new();
        for _ in 0..count {
            let handle = etw.register().expect("数がある");
            prop_assert!(handle != 0 && !handles.contains(&handle));
            handles.push(handle);
        }
        for handle in &handles {
            prop_assert!(etw.is_open(*handle));
            prop_assert_eq!(etw.unregister(*handle), WinError::SUCCESS);
            prop_assert_eq!(etw.unregister(*handle), WinError::INVALID_HANDLE);
        }
    }

    #[test]
    fn prop_activities_are_distinct(count in 1_usize..20) {
        let mut etw = Etw::default();
        let mut seen = vec![[0; 16]];
        for _ in 0..count {
            let activity = etw.create().expect("数がある");
            prop_assert!(!seen.contains(&activity));
            seen.push(activity);
        }
    }
}

#[test]
fn traits_are_taken_once() {
    let mut etw = Etw::default();
    let handle = etw.register().expect("数がある");
    assert_eq!(etw.set_traits(handle, false), Some(WinError::FILE_CORRUPT));
    assert_eq!(etw.set_traits(handle, true), Some(WinError::SUCCESS));
    assert_eq!(etw.set_traits(handle, true), Some(WinError::GEN_FAILURE));
    assert_eq!(etw.set_traits(handle, false), None);
    assert_eq!(etw.set_traits(0, true), Some(WinError::INVALID_HANDLE));
}

/// Windows 実機 (guest/etwprov.c) に渡した特性と、記録した答えの形。
#[test]
fn traits_follow_the_measured_shapes() {
    let recorded: [(&[u8], Traits); 7] = [
        (&[7, 0, b's', b'a', b'k', b'e', 0], Traits::Named),
        (&[3, 0, 0], Traits::Named),
        (&[2, 0], Traits::TooShort),
        (&[8, 0, b's', b'a', b'k', b'e', 0, 0], Traits::Corrupt),
        (&[7, 0, b's', b'a', b'k', b'e'], Traits::Corrupt),
        (&[7, 0, b's', b'a', b'k', b'e', 0, 0], Traits::Corrupt),
        (&[6, 0, b's', b'a', b'k', b'e'], Traits::Corrupt),
    ];
    for (bytes, expected) in recorded {
        assert_eq!(Traits::of(bytes), expected, "{bytes:?}");
    }
}

#[test]
fn a_thread_keeps_its_activity() {
    let mut etw = Etw::default();
    let (first, second) = (ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1)), ThreadId::saved(2, NonZeroU32::MIN, InstanceId::new(1)));
    etw.set_activity(first, [7; 16]);
    assert_eq!((etw.activity(first), etw.activity(second)), ([7; 16], [0; 16]));
}

proptest! {
    #[test]
    fn prop_traits_are_set_at_most_once(given in proptest::collection::vec(any::<bool>(), 1..8)) {
        let mut etw = Etw::default();
        let handle = etw.register().expect("数がある");
        let mut set = false;
        for valid in given {
            let answer = etw.set_traits(handle, valid);
            let expected = match (set, valid) {
                (false, true) => Some(WinError::SUCCESS),
                (false, false) => Some(WinError::FILE_CORRUPT),
                (true, true) => Some(WinError::GEN_FAILURE),
                (true, false) => None,
            };
            prop_assert_eq!(answer, expected);
            set = set || valid;
        }
    }
}
