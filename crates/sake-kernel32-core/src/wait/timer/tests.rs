use proptest::prelude::*;

use super::{Head, Negative, Reasoned, TimerFlags, cycle_period, due_nanos};

/// 小さい値と、符号や桁の端の値。
fn times() -> impl Strategy<Value = i64> {
    prop_oneof![-1000i64..1000, any::<i64>(), Just(i64::MIN), Just(i64::MAX)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn due_times_are_the_remaining_units(wall in prop_oneof![0u64..1000, any::<u64>()], due in times()) {
        let units = if due < 0 { i128::from(due).saturating_neg() } else { i128::from(due).saturating_sub(i128::from(wall)).max(0) };
        let expected = u64::try_from(units.saturating_mul(100)).unwrap_or(u64::MAX);
        prop_assert_eq!(due_nanos(wall, due), expected);
    }

    #[test]
    fn periods_are_milliseconds(millis in prop_oneof![-3i32..4, any::<i32>()]) {
        match cycle_period(millis) {
            Err(Negative) => prop_assert!(millis < 0),
            Ok(period) => prop_assert_eq!(Some(period.map_or(0, std::num::NonZeroU64::get)), u64::try_from(millis).ok().map(|millis| millis.saturating_mul(1_000_000))),
        }
    }

    #[test]
    fn timer_flags_are_two_bits(word in prop_oneof![0u32..8, any::<u32>()]) {
        let got = TimerFlags::of(word);
        prop_assert_eq!(got.is_some(), word < 4);
        if let Some(flags) = got {
            prop_assert_eq!(u32::from(flags.manual) | (u32::from(flags.fine) << 1), word);
        }
    }

    #[test]
    fn only_three_reason_shapes_exist(version in prop_oneof![0u32..2, any::<u32>()], flags in prop_oneof![0u32..4, Just(0x8000_0000u32), any::<u32>()]) {
        let got = Reasoned::of(Head { version, flags });
        prop_assert_eq!(got.is_some(), version == 0 && [1, 2, 0x8000_0000].contains(&flags));
        prop_assert_eq!(got == Some(Reasoned::Simple), version == 0 && flags == 1);
        prop_assert_eq!(got == Some(Reasoned::Detailed), version == 0 && flags == 2);
    }
}
