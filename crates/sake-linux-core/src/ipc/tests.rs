//! 鍵と番号の表の性質。

use crate::userns::View;
use crate::userns::Global;
use proptest::prelude::*;

use super::*;

/// 表の場所の数。
const PLACES: u32 = 1 << 15;

const fn credentials(user: u32, group: u32) -> Caller {
    Caller { user: Global::new(user), group: Global::new(group), capable: user == 0 }
}

#[test]
fn a_forgotten_thread_waits_for_nothing() {
    let mut space = Namespace::default();
    let caller = credentials(1, 1);
    let id = space.semaphores.open(Get { key: PRIVATE, flags: 0o600, most: 1 }, 1, caller, 1).unwrap();
    let by = sem::Actor { thread: 3, process: 3, caller, time: 1 };
    let take = sem::Operating { set: id, operations: vec![sem::Operation { number: 0, change: -1, flags: 0 }] };
    assert_eq!(space.semaphores.operate(take, by), Ok(sem::Applied::Waits));
    space.forget(3);
    assert_eq!(space.semaphores.one(sem::Member { set: id, number: 0 }, sem::Command::Waiting, caller, crate::pidns::View::INITIAL), Ok(0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 持ち主は上の組、同じグループは中の組、他は下の組で決まる。
    #[test]
    fn permission_follows_the_class(mode in 0_u16..0o1000, caller in 0_u32..4, group in 0_u32..4) {
        let permission = Permission { key: 1, owner: credentials(1, 1).ids(), creator: credentials(2, 2).ids(), mode };
        let shift = if caller == 1 || caller == 2 { 6 } else if group == 1 || group == 2 { 3 } else { 0 };
        let granted = u32::from(mode) >> shift;
        let who = credentials(caller, group);
        prop_assert_eq!(permission.check(who, Want::Read).is_ok(), caller == 0 || granted & 4 != 0);
        prop_assert_eq!(permission.check(who, Want::Write).is_ok(), caller == 0 || granted & 2 != 0);
        prop_assert_eq!(permission.allows(who, 0).is_ok(), true);
        prop_assert_eq!(permission.governs(who).is_ok(), caller <= 2);
    }

    /// どの並びでも、書いた持ち主と権限を読み戻せて、引き継げる。
    #[test]
    fn ownership_round_trips_through_every_layout(mode in 0_u16..0o1000, user in 0_u32..60_000, group in 0_u32..60_000) {
        let permission = Permission { key: 3, owner: credentials(user, group).ids(), creator: credentials(user, group).ids(), mode };
        for layout in [Layout::Old, Layout::Narrow, Layout::Wide, Layout::Padded] {
            let mut record = [0; 120];
            layout.describe(&mut record, &permission, View::INITIAL);
            let ownership = Ownership { user, group, mode: mode.into() };
            prop_assert_eq!(layout.ownership(&record), Ok(ownership));
            prop_assert_eq!(layout.ownership(&record[..4]), Err(Errno::BadAddress));
            let mut taken = Permission { key: 3, owner: credentials(0, 0).ids(), creator: credentials(0, 0).ids(), mode: 0 };
            prop_assert_eq!(taken.hand_over(ownership, View::INITIAL), Ok(()));
            prop_assert_eq!((taken.owner, taken.mode), (permission.owner, mode));
            prop_assert_eq!(taken.hand_over(Ownership { user: u32::MAX, group: 0, mode: 0 }, View::INITIAL), Err(Errno::Invalid));
        }
    }

    /// 同じ鍵は同じものを指し、消すと番号も鍵も引けない。番号は使い回さない。
    #[test]
    fn keys_name_one_object(key in 1_u32..5, rounds in 1_usize..5) {
        let caller = credentials(1000, 1000);
        let mut table: Table<u32> = Table::default();
        let get = |flags| Get { key, flags, most: 2 };
        let mut used = Vec::new();
        for object in 0..rounds {
            prop_assert_eq!(table.find(get(0), caller), Err(Errno::NoEntry));
            prop_assert_eq!(table.find(get(0o1600), caller), Ok(Found::New));
            let id = table.insert(get(0o1600), caller.ids(), 7).unwrap();
            prop_assert!(!used.contains(&id), "{object}");
            used.push(id);
            prop_assert_eq!(table.find(get(0), caller), Ok(Found::Old(id)));
            prop_assert_eq!(table.find(get(0o3000), caller), Err(Errno::Exists));
            prop_assert_eq!((get(0o3000).exclusive(), get(0o1000).exclusive()), (true, false));
            prop_assert_eq!(table.find(get(0o600), credentials(5, 5)), Err(Errno::Access));
            prop_assert_eq!(table.get(id).unwrap().object, 7);
            table.get_mut(id).unwrap().object = 8;
            prop_assert_eq!(table.at(id).map(|(found, entry)| (found, entry.object)), Ok((id, 8)));
            prop_assert_eq!(table.highest(), id % PLACES);
            prop_assert_eq!(table.iter().count(), 1);
            let second = table.insert(Get { key: PRIVATE, flags: 0o600, most: 2 }, caller.ids(), 9).unwrap();
            prop_assert_eq!((table.len(), table.is_empty()), (2, false));
            prop_assert_eq!(table.find(Get { key: PRIVATE, flags: 0, most: 2 }, caller), Err(Errno::NoSpace));
            prop_assert_eq!(table.remove(id).unwrap().object, 8);
            prop_assert_eq!(table.remove(id), Err(Errno::Invalid));
            prop_assert_eq!(table.get(id).err(), Some(Errno::Invalid));
            table.remove(second).unwrap();
        }
        prop_assert!(table.is_empty());
    }
}
