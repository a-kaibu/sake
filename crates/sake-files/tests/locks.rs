//! 鍵の並びの性質の試験。

mod common;

use proptest::prelude::*;
use sake_files::{Access, Create, Extent, From, LastLink, Lock, LockKind, Open, Path, RecordOwner, Status, Wanted};

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// 並ぶのは持たれている鍵だけで、待つものは待たせる鍵に付き、閉じれば無くなる。LSM の無いカーネルに無い `attr` は開けない。
    #[test]
    fn listed_locks_follow_what_is_held(first in 0_u64..1000, length in 1_u64..1000, waits: bool) {
        let mut files = common::files().unwrap();
        let name = Path { from: From::Current, name: b"/dev/null" };
        let how = Open { access: Access::ReadWrite, status: Status::default(), create: Create::No, link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
        let (held, other) = (files.open(name, how).unwrap(), files.open(name, how).unwrap());
        let extent = Extent { first, last: first.saturating_add(length).saturating_sub(1) };
        files.record_set(held, Wanted { by: RecordOwner::Open, extent, lock: Some(Lock::Shared) }, false).unwrap();
        prop_assert!(files.flock(held, Some(Lock::Exclusive), false).unwrap());
        prop_assert!(!files.flock(other, Some(Lock::Shared), waits).unwrap());

        let listed = files.locks_listed().unwrap();
        prop_assert_eq!(listed.len(), 2);
        prop_assert_eq!((listed[0].kind, listed[0].lock, listed[0].pid), (LockKind::Flock, Lock::Exclusive, Some(2)));
        prop_assert_eq!(listed[0].waiters.len(), usize::from(waits));
        prop_assert_eq!((listed[1].kind, listed[1].pid, listed[1].extent), (LockKind::Ofd, None, extent));

        files.close(held).unwrap();
        prop_assert!(files.locks_listed().unwrap().is_empty());
        let attribute = Path { from: From::Current, name: b"/proc/self/attr/current" };
        prop_assert!(files.open(attribute, how).is_err());
    }
}
