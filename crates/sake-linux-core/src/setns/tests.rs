use proptest::prelude::*;

use super::*;

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::Cgroup), Just(Kind::Ipc), Just(Kind::Mount), Just(Kind::Network), Just(Kind::Pid), Just(Kind::Time), Just(Kind::User), Just(Kind::Uts)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_descriptor_names_its_own_kind(nstype in prop_oneof![any::<u32>(), Just(0), kind().prop_map(Kind::flag)], held in kind()) {
        let answer = named(nstype, held);
        prop_assert_eq!(answer.is_ok(), nstype == 0 || nstype == held.flag());
        prop_assert!(answer.is_err() || answer == Ok(held.flag()));
    }

    #[test]
    fn a_process_takes_namespace_flags(flags in prop_oneof![any::<u32>(), prop::collection::vec(kind(), 0..4).prop_map(|kinds| kinds.iter().fold(0, |all, kind| all | kind.flag()))]) {
        prop_assert_eq!(chosen(flags).is_ok(), flags != 0 && flags & !EVERY == 0);
    }

    #[test]
    fn a_user_space_is_entered_once_and_alone(there in any::<bool>(), alone in any::<bool>(), capable in any::<bool>()) {
        let answer = user(Rejoining { there, alone, capable });
        prop_assert_eq!(answer.is_ok(), !there && alone && capable);
        prop_assert_eq!(answer == Err(Errno::Invalid), there || !alone);
    }

    #[test]
    fn an_owned_space_needs_both_capabilities(held in kind(), alone in any::<bool>(), over_target in any::<bool>(), over_own in any::<bool>()) {
        let answer = owned(held, alone, Entry { over_target, over_own });
        prop_assert_eq!(answer == Err(Errno::TooManyUsers), held == Kind::Time && !alone);
        prop_assert!(answer.is_err() || (over_target && over_own));
    }
}
