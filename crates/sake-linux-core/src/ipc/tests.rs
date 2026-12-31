//! 鍵と番号の表の性質。

use proptest::prelude::*;

use super::*;

const fn credentials(user: u32, group: u32) -> Credentials {
    Credentials { user, group }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 持ち主は上の組、同じグループは中の組、他は下の組で決まる。
    #[test]
    fn permission_follows_the_class(mode in 0_u16..0o1000, caller in 0_u32..4, group in 0_u32..4) {
        let permission = Permission { key: 1, owner: credentials(1, 1), creator: credentials(2, 2), mode };
        let shift = if caller == 1 || caller == 2 { 6 } else if group == 1 || group == 2 { 3 } else { 0 };
        let granted = u32::from(mode) >> shift;
        let who = credentials(caller, group);
        prop_assert_eq!(permission.check(who, Want::Read).is_ok(), caller == 0 || granted & 4 != 0);
        prop_assert_eq!(permission.check(who, Want::Write).is_ok(), caller == 0 || granted & 2 != 0);
        prop_assert_eq!(permission.allows(who, 0).is_ok(), true);
        prop_assert_eq!(permission.governs(who).is_ok(), caller <= 2);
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
            let id = table.insert(get(0o1600), caller, 7).unwrap();
            prop_assert!(!used.contains(&id), "{object}");
            used.push(id);
            prop_assert_eq!(table.find(get(0), caller), Ok(Found::Old(id)));
            prop_assert_eq!(table.find(get(0o3000), caller), Err(Errno::Exists));
            prop_assert_eq!(table.find(get(0o600), credentials(5, 5)), Err(Errno::Access));
            prop_assert_eq!(table.get(id).unwrap().object, 7);
            table.get_mut(id).unwrap().object = 8;
            prop_assert_eq!(table.at(id).map(|(found, entry)| (found, entry.object)), Ok((id, 8)));
            prop_assert_eq!(table.highest(), id % PLACES);
            prop_assert_eq!(table.iter().count(), 1);
            let second = table.insert(Get { key: PRIVATE, flags: 0o600, most: 2 }, caller, 9).unwrap();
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
