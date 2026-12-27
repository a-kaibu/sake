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
}
