//! 縮めた記録。

use kome::Duration;
use proptest::prelude::*;
use sake::end::End;
use sake_host_fake::Behavior;
use sake::run::{Options, Reference};
use sake_trace::{Event, Keep, ReplayError, Trace};
use sake_testkit::{HEADLESS, HEADLESS_GOLDEN};
use crate::tools::*;

proptest! {
    #![proptest_config(ProptestConfig { cases: 6, ..ProptestConfig::default() })]

    /// 縮めた記録は元より短く、同じ終わり方で再生される。もう一度縮めても変わらない。
    #[test]
    fn a_minimized_run_keeps_its_end(behavior in behaviors()) {
        let behavior = Behavior { chunk: Some(behavior.chunk.unwrap_or(4)), duplicate: true, halt_after: None, ..behavior };
        let (outcome, trace) = record(HEADLESS, behavior, Options::default());
        let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap();
        prop_assert!(minimized.events.len() < trace.events.len(), "{} -> {}", trace.events.len(), minimized.events.len());
        let replayed = round_trip(HEADLESS, &minimized, Options::default()).unwrap();
        prop_assert_eq!(replayed.end, outcome.end);
        prop_assert_eq!(sake_windows::trace::minimize(&minimized, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap(), minimized);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// 出力の一部を保つように縮めた記録は、短く、その一部を出力し、記録として再生できる。
    /// 元の出力に無い並びを保たせようとすると断る。
    #[test]
    fn a_minimized_run_keeps_the_chosen_output(chunk in 1u32..6, start in 0usize..400, len in 1usize..24) {
        let golden = HEADLESS_GOLDEN;
        let start = start.min(golden.len().saturating_sub(1));
        let wanted = golden.get(start..start.saturating_add(len).min(golden.len())).unwrap().to_vec();
        let behavior = Behavior { chunk: Some(chunk), duplicate: true, ..Behavior::default() };
        let (_, trace) = record(HEADLESS, behavior, Options::default());
        let keep = Keep::Output(wanted.clone());
        let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &keep).unwrap();
        prop_assert!(minimized.events.len() < trace.events.len());
        let replayed = round_trip(HEADLESS, &minimized, Options::default());
        prop_assert!(replayed.is_ok(), "{replayed:?}");
        let mut output = Vec::new();
        for event in &minimized.events {
            if let Event::Write { bytes, .. } = event {
                output.extend_from_slice(bytes);
            }
        }
        prop_assert!(output.windows(wanted.len()).any(|window| window == wanted.as_slice()));
        let mut absent = wanted;
        absent.push(0);
        prop_assert_eq!(sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::Output(absent)), Err(ReplayError::NotKept));
    }
}

#[test]
fn minimizing_merges_short_transfers() {
    let submits = |trace: &Trace| trace.events.iter().filter(|event| matches!(event, Event::Submit { .. })).count();
    let (outcome, trace) = record(HEADLESS, Behavior { chunk: Some(1), latency: Duration::from_nanos(2_000_000), ..Behavior::default() }, Options::default());
    let minimized = sake_windows::trace::minimize(&trace, &mut Reference, HEADLESS, Options::default(), &Keep::End).unwrap();
    assert!(submits(&minimized) < submits(&trace), "{} -> {}", submits(&trace), submits(&minimized));
    assert!(!minimized.events.iter().any(|event| matches!(event, Event::Poll { finished: Some(polled), .. } if polled.ticket.part > 1)));
    assert_eq!(sake_windows::trace::replay(&minimized, &mut Reference, HEADLESS, Options::default()).unwrap().end, outcome.end);
}

/// 縮めた記録は台本のホストで転送を受けた時刻に終端させるので、読み終えた後の時刻を終わり方に使う実行は、
/// どの形でも終わり方を保たない。そのときは元の記録を返す (保たない短い記録を返さない)。
#[test]
fn a_shape_that_changes_the_end_is_not_taken() {
    use sake_testkit::synth::{Arg, Call, Name, program};
    let open = Call::kernel32("CreateFileA", &[Arg::Name(Name::Data), Arg::Value(0x8000_0000), Arg::Value(1), Arg::Value(0), Arg::Value(3), Arg::Value(0), Arg::Value(0)]);
    let read = Call::kernel32("ReadFile", &[Arg::Result(0), Arg::Data(0), Arg::Value(64), Arg::Data(128), Arg::Value(0)]);
    let exe = program(&[open, read, Call::kernel32("GetTickCount", &[])], &[]);
    let behavior = Behavior { chunk: Some(4), latency: Duration::from_nanos(40_000_000), ..Behavior::default() };
    let (outcome, trace) = record(&exe, behavior, Options::default());
    assert!(matches!(outcome.end, End::Exited { code, .. } if code >= 40), "読み終えた後の時刻 {:?}", outcome.end);
    assert_eq!(sake_windows::trace::minimize(&trace, &mut Reference, exe.as_slice(), Options::default(), &Keep::End).unwrap(), trace);
}
