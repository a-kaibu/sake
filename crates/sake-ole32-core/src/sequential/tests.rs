//! 取り置きの時刻を、取り置いた時刻を全て並べた模型と突き合わせる。

use proptest::prelude::*;
use std::collections::VecDeque;

use super::{GREGORIAN, Ticks};

/// 時計の読みの列と、それぞれで何回引くか。時計は戻りもする。
fn calls() -> impl Strategy<Value = Vec<(u64, u16)>> {
    let now = prop_oneof![0u64..3000, 1u64 << 60..(1u64 << 60).wrapping_add(3000)];
    proptest::collection::vec((now, 0u16..1500), 0..6)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn ticks_match_the_model(calls in calls()) {
        let mut ticks = Ticks::default();
        let mut reserved: VecDeque<u64> = VecDeque::new();
        let mut reserved_end = 0u64;
        for (now, count) in calls {
            for _ in 0..count {
                if reserved.is_empty() {
                    let start = now.wrapping_add(GREGORIAN).max(reserved_end);
                    reserved_end = start.wrapping_add(1000);
                    reserved.extend(start..reserved_end);
                }
                prop_assert_eq!(Some(ticks.take(now)), reserved.pop_front());
            }
        }
    }
}
