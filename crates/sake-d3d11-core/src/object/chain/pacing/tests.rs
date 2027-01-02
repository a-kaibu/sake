use core::num::NonZeroU64;

use proptest::prelude::*;

use super::{Frame, Queue};

/// 60 Hz の帰線の周期。
const PERIOD: NonZeroU64 = NonZeroU64::new(16_666_667).unwrap();

/// `depth` 枚前を待つ Present を、間隔の並び `intervals` で呼んだ時の、一回ごとの待ち (周期の十分の一を単位)。
fn waits(depth: usize, intervals: &[u32]) -> Vec<u64> {
    let (mut queue, mut now) = (Queue::default(), PERIOD.get().saturating_mul(10).saturating_add(PERIOD.get() / 2));
    let mut waited = Vec::new();
    for &interval in intervals {
        queue.push(Frame { interval, now, period: PERIOD });
        let wake = queue.shown(depth).max(now);
        waited.push(wake.saturating_sub(now).saturating_mul(10).saturating_add(PERIOD.get() / 2) / PERIOD);
        now = wake;
    }
    waited
}

#[test]
fn a_flipping_chain_waits_as_the_real_machine_does() {
    // 実機: 初めの 3 回は待たず、4 回目は端数、以後は一周期。間隔を 0 にしても、並んだ 3 枚の分は待つ。間隔を 1 に
    // 戻すと、帰線の直後から 3 回は待たず、4 回目は一周期。
    assert_eq!(waits(3, &[1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1]), [0, 0, 0, 5, 10, 10, 10, 10, 10, 10, 10, 0, 0, 0, 0, 0, 0, 10]);
}

proptest! {
    #[test]
    fn frames_are_shown_in_order(steps in prop::collection::vec((0u32..5, 0u64..100_000_000), 1..40), depth in 0usize..20) {
        let (mut queue, mut now) = (Queue::default(), 0u64);
        for (interval, pause) in steps {
            now = now.saturating_add(pause);
            let before = queue.shown(0);
            queue.push(Frame { interval, now, period: PERIOD });
            prop_assert!(queue.shown(0) >= before.max(now));
            prop_assert_eq!(queue.shown(1), before);
            if interval != 0 {
                prop_assert_eq!(queue.shown(0) % PERIOD.get(), 0);
                prop_assert!(queue.shown(0) > now);
            }
            prop_assert!(queue.shown(depth) <= queue.shown(0));
            prop_assert_eq!(queue.shown(depth.saturating_add(17)), 0);
        }
    }
}
