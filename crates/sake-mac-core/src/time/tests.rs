use proptest::prelude::*;

use super::{Duration, Moment, file_time, moment};

fn timeval(seconds: i64, micros: i32) -> [u8; 16] {
    // 末尾の詰め物は読まない。
    let mut bytes = [0xff; 16];
    bytes[..8].copy_from_slice(&seconds.to_le_bytes());
    bytes[8..12].copy_from_slice(&micros.to_le_bytes());
    bytes
}

/// 秒だけなら上限を超えても、逆符号の端数を足せば収まる。
#[test]
fn file_time_limits_apply_after_combining_both_fields() {
    assert_eq!(file_time(timeval(9_223_372_037, -145_225)), (9_223_372_036, 854_775_000));
    assert_eq!(file_time(timeval(-9_223_372_037, 145_225)), (-9_223_372_037, 145_225_000));
    assert_eq!(file_time(timeval(i64::MAX, -1)), (9_223_372_036, 854_775_807));
    assert_eq!(file_time(timeval(i64::MIN, 1)), (-9_223_372_037, 145_224_192));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// utimes は端数を繰り上げ・繰り下げる。select が受ける待ち時間は負でなく、端数は 1 秒未満に限る。
    #[test]
    fn file_times_and_waits_interpret_the_same_timeval_differently(
        seconds in -1_000_000..1_000_000_i64,
        micros in prop_oneof![any::<i32>(), 0..1_000_000_i32, Just(-1), Just(1_000_000)],
    ) {
        let bytes = timeval(seconds, micros);
        let (whole, nanos) = file_time(bytes);
        prop_assert!(nanos < 1_000_000_000);
        let elapsed = whole.wrapping_mul(1_000_000_000).wrapping_add(i64::from(nanos));
        let given = seconds.wrapping_mul(1_000_000).wrapping_add(i64::from(micros));
        prop_assert_eq!(elapsed, given.wrapping_mul(1_000));
        let valid = seconds >= 0 && (0..1_000_000).contains(&micros);
        prop_assert_eq!(crate::poll::timeval(bytes), valid.then_some(elapsed.cast_unsigned()));
    }

    #[test]
    fn timevals_keep_whole_microseconds(seconds in any::<u64>(), nanos in 0..1_000_000_000_u32) {
        let elapsed = Duration::new(seconds, nanos);
        let got = Moment::from_unix_time(elapsed);
        prop_assert_eq!(got.seconds, seconds);
        let micros = u128::from(got.seconds).wrapping_mul(1_000_000).wrapping_add(u128::from(got.microseconds));
        prop_assert_eq!(micros, elapsed.as_micros());
    }

    #[test]
    fn a_moment_is_the_ticks_cut_to_microseconds(ticks: u64) {
        let got = moment(ticks);
        prop_assert!(got.microseconds < 1_000_000);
        let microseconds = u128::from(got.seconds).wrapping_mul(1_000_000).wrapping_add(u128::from(got.microseconds));
        prop_assert_eq!(microseconds, u128::from(ticks / 10));
    }
}

proptest::proptest! {
    #[test]
    fn a_sleep_lasts_its_seconds_and_nanoseconds(seconds: i64, nanoseconds: i64) {
        let length = super::asleep(super::Timespec { seconds, nanoseconds });
        let expected = (seconds >= 0 && (0..1_000_000_000).contains(&nanoseconds))
            .then(|| u64::try_from(i128::from(seconds).saturating_mul(1_000_000_000).saturating_add(i128::from(nanoseconds)).min(i128::from(u64::MAX))).unwrap());
        proptest::prop_assert_eq!(length, expected);
    }
}
