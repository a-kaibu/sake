use core::convert::identity;

use proptest::prelude::*;

use super::*;

/// 呼び返しが止めた答えと、呼び尽くした答え。
const ENDINGS: Endings = Endings { stopped: Answer::new(7), listed: Answer::new(8) };

proptest! {
    /// 呼び返しは並びの順に一度ずつで、0 が返ればそこで止まる。
    #[test]
    fn the_calls_run_in_order_until_zero(results in prop::collection::vec((any::<u32>(), 0_u32..4), 0..12)) {
        let calls = results.iter().map(|(value, _)| vec![Argument::Value(*value)]).collect();
        let mut step = Callbacks::new(Va::new(0x1234), calls).next(identity, ENDINGS.listed);
        let mut seen = Vec::new();
        let answer = loop {
            match step {
                Step::Done(answer) => break answer,
                Step::Ask(invoke, next) => {
                    prop_assert_eq!(invoke.target, 0x1234);
                    let (value, result) = results[seen.len()];
                    prop_assert_eq!(invoke.args, vec![Argument::Value(value)]);
                    seen.push(result);
                    step = next.returned(&Returned { value: result, blocks: Vec::new() }, identity, ENDINGS);
                }
            }
        };
        let stop = results.iter().position(|(_, result)| *result == 0);
        prop_assert_eq!(seen.len(), stop.map_or(results.len(), |at| at.saturating_add(1)));
        prop_assert_eq!(answer, if stop.is_some() { ENDINGS.stopped } else { ENDINGS.listed });
    }
}
