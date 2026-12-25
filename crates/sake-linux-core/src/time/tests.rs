use proptest::prelude::*;

use super::*;

/// 境の値に寄せたナノ秒。
fn nanos() -> impl Strategy<Value = u64> {
    prop_oneof![0..SECOND, 999_999_998..1_000_000_002_u64, Just(NOW), Just(OMIT), any::<u64>()]
}

fn seconds() -> impl Strategy<Value = i64> {
    prop_oneof![-2..3_i64, any::<i64>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn moments_split_at_the_second(nanos in any::<u64>()) {
        let at = moment(nanos);
        prop_assert!(at.nanos < SECOND);
        prop_assert_eq!(at.seconds.checked_mul(SECOND).and_then(|whole| whole.checked_add(at.nanos)), Some(nanos));
    }

    #[test]
    fn waits_are_checked(seconds in seconds(), nanos in nanos()) {
        let fits = seconds >= 0 && nanos < SECOND;
        prop_assert_eq!(wait((seconds, nanos)).is_ok(), fits);
        let whole = i128::from(seconds).saturating_mul(i128::from(SECOND)).saturating_add(i128::from(nanos));
        let wanted = if fits { Ok(u64::try_from(whole).unwrap_or(u64::MAX)) } else { Err(Errno::Invalid) };
        prop_assert_eq!(span((seconds, nanos)), wanted);
    }

    #[test]
    fn touches_are_told_apart(seconds in seconds(), nanos in nanos()) {
        let wanted = if nanos == 0x3FFF_FFFF {
            Ok(Touched::Now)
        } else if nanos == 0x3FFF_FFFE {
            Ok(Touched::Keep)
        } else if nanos < 1_000_000_000 {
            Ok(Touched::At { seconds, nanos: nanos.try_into().unwrap() })
        } else {
            Err(Errno::Invalid)
        };
        prop_assert_eq!(touched((seconds, nanos)), wanted);
    }
}
