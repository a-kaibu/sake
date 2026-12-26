use proptest::prelude::*;

use super::*;

fn number() -> impl Strategy<Value = u32> {
    prop_oneof![Just(1000_u32), Just(1001), Just(5)]
}

fn identity() -> impl Strategy<Value = Identity> {
    (number(), number()).prop_map(|(user, group)| Identity { user, group })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_owner_changes_ownership(owner in identity(), caller in identity(), mode in 0..0o7777_u16, directory in any::<bool>(), user in proptest::option::of(number()), group in proptest::option::of(number())) {
        let wanted = Ownership { user, group };
        let allowed = (user.is_none() && group.is_none()) || (owner.user == caller.user && user.is_none_or(|user| user == owner.user) && group.is_none_or(|group| group == caller.group || group == owner.group));
        match owned(owner, caller, mode, directory, wanted) {
            Ok((after, kept)) => {
                prop_assert!(allowed);
                prop_assert_eq!(after, Identity { user: owner.user, group: group.unwrap_or(owner.group) });
                prop_assert_eq!(kept & !0o6000, mode & !0o6000);
                prop_assert_eq!(kept & SET_USER, if directory { mode & SET_USER } else { 0 });
                if !directory && mode & GROUP_RUNS != 0 {
                    prop_assert_eq!(kept & SET_GROUP, 0);
                }
            }
            Err(refusal) => {
                prop_assert!(!allowed);
                prop_assert_eq!(refusal, Refusal::NotPermitted);
            }
        }
    }
}
