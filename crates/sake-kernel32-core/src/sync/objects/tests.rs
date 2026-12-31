use proptest::prelude::*;

use super::{Closed, ObjectName, Objects, Shared};
use crate::sync::MutexKey;

proptest! {
    #[test]
    fn handles_are_counted_until_the_last_close(number in 0u32..4, more in 0u32..5, text in prop::collection::vec(1u16..200, 1..4), global in any::<bool>()) {
        let object = Shared::Mutex(MutexKey::new(number));
        let name = ObjectName { global, text };
        let mut objects = Objects::default();
        prop_assert_eq!(objects.find(&name), None);
        prop_assert!(objects.opened(object).is_err());
        prop_assert!(objects.closed(object).is_err());
        prop_assert_eq!(objects.insert(object, Some(name.clone())), Ok(()));
        prop_assert!(objects.insert(object, None).is_err());
        prop_assert!(objects.insert(Shared::Mutex(MutexKey::new(9)), Some(name.clone())).is_err());
        prop_assert_eq!(objects.find(&name), Some(object));
        for _ in 0..more {
            prop_assert_eq!(objects.opened(object), Ok(()));
        }
        for _ in 0..more {
            prop_assert_eq!(objects.closed(object), Ok(Closed::Open));
        }
        prop_assert_eq!(objects.closed(object), Ok(Closed::Last));
        prop_assert_eq!(objects.find(&name), None);
        prop_assert!(objects.closed(object).is_err());
    }

    /// 大文字と小文字の違う名前は、同じ名前空間の選んだ種類だけが引け、共有の資源の鍵は重ならない。
    #[test]
    fn names_are_found_in_every_case(text in "[a-z]{1,8}", global in any::<bool>(), made in 1u32..20) {
        let mut objects = Objects::default();
        let keys: Vec<_> = (0..made).filter_map(|_| objects.next_share()).collect();
        let mut apart = keys.clone();
        apart.dedup();
        prop_assert_eq!(apart.len(), keys.len());
        let object = Shared::Resource(keys[0]);
        let name = |text: &str, global| ObjectName { global, text: text.encode_utf16().collect() };
        prop_assert_eq!(objects.insert(object, Some(name(&text, global))), Ok(()));
        let upper = name(&text.to_ascii_uppercase(), global);
        prop_assert_eq!(objects.find_any_case(&upper, |_| true), Some(object));
        prop_assert_eq!(objects.find_any_case(&upper, |other| other != object), None);
        prop_assert_eq!(objects.find_any_case(&name(&text, !global), |_| true), None);
        prop_assert!(objects.holds(object));
    }
}
