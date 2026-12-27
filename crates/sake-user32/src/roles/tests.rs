use proptest::prelude::*;
use sake::win::args::Hwnd;

use super::Roles;
use crate::Role;

fn role() -> impl Strategy<Value = Role> {
    prop_oneof![Just(Role::Guest), Just(Role::Screen)]
}

proptest! {
    #[test]
    fn the_roles_follow_a_map(calls in proptest::collection::vec((0_u32..4, role()), 0..48)) {
        let mut roles = Roles::default();
        let mut screens = std::collections::BTreeSet::new();
        for (hwnd, role) in calls {
            if role == Role::Screen {
                screens.insert(hwnd);
            } else {
                screens.remove(&hwnd);
            }
            roles.put(Hwnd(hwnd), role);
            for hwnd in 0..4 {
                let screen = screens.contains(&hwnd);
                prop_assert_eq!(*roles.of(Hwnd(hwnd)) == Role::Screen, screen);
                prop_assert_eq!(roles.of_mut(Hwnd(hwnd)).is_some(), screen);
            }
        }
    }
}
