use proptest::prelude::*;

use super::*;

#[test]
fn ranges_are_what_linux_reports() {
    assert_eq!([0, 1, 2, 3, 5, 6].map(priorities), [Ok((0, 0)), Ok((1, 99)), Ok((1, 99)), Ok((0, 0)), Ok((0, 0)), Ok((0, 0))]);
    assert_eq!([4, 8, u32::MAX].map(priorities), [Err(Errno::Invalid); 3]);
}

proptest! {
    #[test]
    fn only_the_normal_policy_is_set(policy in prop_oneof![0..8_u32, Just(RESET_ON_FORK), Just(RESET_ON_FORK | FIFO), any::<u32>()], priority in 0..120_u32, caller in 0..3_u32, target in 0..3_u32) {
        let users = Users { caller, target };
        let decided = scheduler(Wanted { policy, priority }, users);
        let allowed = caller == 0 || caller == target;
        prop_assert_eq!(decided.is_ok(), policy == NORMAL && priority == 0 && allowed);
        let range = priorities(policy & !RESET_ON_FORK);
        if range.is_ok_and(|(lowest, highest)| !(lowest..=highest).contains(&priority)) {
            prop_assert_eq!(decided, Err(Declined::Error(Errno::Invalid)));
        }
        prop_assert_eq!(parameter(priority, users).is_ok(), priority == 0 && allowed);
    }
}
