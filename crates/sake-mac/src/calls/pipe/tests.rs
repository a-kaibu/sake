//! 作った時刻が 1970 年の始まりでも、次の fstat で時刻が変わらない。

use proptest::prelude::*;
use super::{StandardPipe, Time, Times};

fn fields(times: Times) -> [Time; 3] {
    [times.accessed, times.modified, times.changed]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 最初に見た標準入力の到着時刻は、読み切った後の次の到着まで変わらない。
    #[test]
    fn input_keeps_the_first_arrival(seconds in prop_oneof![Just(0), any::<i64>()]) {
        let mut pipe = StandardPipe::default();
        let first = Time { seconds, nanos: 0 };
        let later = Time { seconds, nanos: 100 };
        pipe.seen(first);
        pipe.seen(later);
        prop_assert_eq!(fields(pipe.times(later)), [first; 3]);
        pipe.drained = true;
        pipe.seen(later);
        prop_assert_eq!(fields(pipe.times(later)), [first, later, later]);
    }

    /// まだ入力の来ない読み口と書き口は、最初に見た時刻を記憶する。書いた後も読み出し時刻はそのまま。
    #[test]
    fn an_idle_pipe_keeps_its_creation_time(seconds in prop_oneof![Just(0), any::<i64>()]) {
        let mut pipe = StandardPipe::default();
        let first = Time { seconds, nanos: 0 };
        let later = Time { seconds, nanos: 100 };
        prop_assert_eq!(fields(pipe.times(first)), [first; 3]);
        prop_assert_eq!(fields(pipe.sent_times(first)), [first; 3]);
        prop_assert_eq!(fields(pipe.times(later)), [first; 3]);
        prop_assert_eq!(fields(pipe.sent_times(later)), [first; 3]);
        pipe.send(later);
        prop_assert_eq!(fields(pipe.sent_times(later)), [first, later, later]);
    }
}
