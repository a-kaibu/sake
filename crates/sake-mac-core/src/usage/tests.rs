use proptest::prelude::*;

use super::Usage;

fn usage() -> impl Strategy<Value = Usage> {
    let number = prop_oneof![0_u64..10_000_000_000, any::<u64>()];
    proptest::array::uniform6(number).prop_map(|[user, system, peak, faults, voluntary, involuntary]| Usage { user, system, peak, faults, voluntary, involuntary })
}

proptest! {
    #[test]
    fn usages_are_added(one in usage(), other in usage()) {
        let joined = one.joined(other);
        let sum = |a: u64, b: u64| u64::try_from(u128::from(a).saturating_add(u128::from(b)).min(u128::from(u64::MAX))).unwrap();
        prop_assert_eq!(joined, Usage { user: sum(one.user, other.user), system: sum(one.system, other.system), peak: if one.peak > other.peak { one.peak } else { other.peak }, faults: sum(one.faults, other.faults), voluntary: sum(one.voluntary, other.voluntary), involuntary: sum(one.involuntary, other.involuntary) });
    }

    #[test]
    fn a_usage_is_written_as_rusage(usage in usage()) {
        let words: Vec<u64> = usage.written().as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect();
        prop_assert_eq!(words.len(), 18);
        let nanos = |at: usize| u128::from(words[at]).saturating_mul(1_000_000_000).saturating_add(u128::from(words[at.saturating_add(1)]).saturating_mul(1000));
        prop_assert!(words[1] < 1_000_000 && words[3] < 1_000_000);
        prop_assert!(u128::from(usage.user).checked_sub(nanos(0)).is_some_and(|rest| rest < 1000));
        prop_assert!(u128::from(usage.system).checked_sub(nanos(2)).is_some_and(|rest| rest < 1000));
        let longs = [usage.peak, 0, 0, 0, usage.faults, 0, 0, 0, 0, 0, 0, 0, usage.voluntary, usage.involuntary];
        prop_assert_eq!(&words[4..], longs.as_slice());
    }
}
