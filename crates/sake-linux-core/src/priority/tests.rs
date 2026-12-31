use proptest::prelude::*;

use super::{change, permitted, strongest, Holder, Named, Niceness, Which};
use crate::errno::Errno;
use crate::ioprio::IoPriority;

fn holder() -> impl Strategy<Value = Holder> {
    (1_u32..6, 1_u32..4, 0_u32..3, -20_i32..=19).prop_map(|(process, group, user, nice)| Holder { process, group, user, niceness: Niceness::clamped(nice), io: IoPriority::default() })
}

pub(crate) fn which() -> impl Strategy<Value = Which> {
    prop_oneof![(1_u32..8).prop_map(Which::Process), (1_u32..5).prop_map(Which::Group), (0_u32..4).prop_map(Which::User)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn values_are_held_in_range(value in any::<i32>()) {
        let niceness = Niceness::clamped(value);
        prop_assert_eq!(i32::from(niceness.value()), value.clamp(-20, 19));
        prop_assert_eq!(niceness.rank(), u64::try_from(20_i32.saturating_sub(value.clamp(-20, 19))).unwrap());
    }

    #[test]
    fn nicer_processes_get_shorter_turns(low in -20_i32..19, base in 0_u64..10_000_000) {
        let (stronger, weaker) = (Niceness::clamped(low), Niceness::clamped(low.saturating_add(1)));
        prop_assert!(stronger.slice(base) >= weaker.slice(base));
        prop_assert!(weaker.slice(base) >= 1);
        prop_assert_eq!(Niceness::default().slice(base), base.max(1));
    }

    #[test]
    fn zero_names_the_caller(caller in holder(), number in 0_u32..3, who in 0_u32..5) {
        let named = Which::numbered(Named { which: number, who }, &caller).unwrap();
        if who == 0 {
            prop_assert!(named.covers(&caller));
        }
        prop_assert_eq!(Which::numbered(Named { which: number.saturating_add(3), who }, &caller), Err(Errno::Invalid));
    }

    #[test]
    fn the_answer_is_the_strongest(holders in prop::collection::vec(holder(), 0..8), which in which()) {
        let expected = holders.iter().filter(|each| which.covers(each)).map(|each| each.niceness.rank()).max();
        prop_assert_eq!(strongest(&holders, which), expected.ok_or(Errno::NoProcess));
    }

    #[test]
    fn only_the_superuser_raises_priority(user in 0_u32..3, holder in holder(), wanted in -20_i32..=19) {
        let wanted = Niceness::clamped(wanted);
        let expected = if user == 0 {
            Ok(())
        } else if user != holder.user {
            Err(Errno::NotPermitted)
        } else if wanted < holder.niceness {
            Err(Errno::Access)
        } else {
            Ok(())
        };
        prop_assert_eq!(permitted(user, &holder, wanted), expected);
    }

    #[test]
    fn the_allowed_ones_change(holders in prop::collection::vec(holder(), 0..8), user in 0_u32..3, which in which(), wanted in -20_i32..=19) {
        let wanted = Niceness::clamped(wanted);
        let (changed, answer) = change(&holders, user, which, wanted);
        let covered: Vec<_> = holders.iter().filter(|each| which.covers(each)).collect();
        let allowed: Vec<u32> = covered.iter().filter(|each| permitted(user, each, wanted).is_ok()).map(|each| each.process).collect();
        prop_assert_eq!(&changed, &allowed);
        let refused = covered.iter().filter_map(|each| permitted(user, each, wanted).err()).next_back();
        let expected = refused.map_or(if covered.is_empty() { Err(Errno::NoProcess) } else { Ok(()) }, Err);
        prop_assert_eq!(answer, expected);
    }
}
