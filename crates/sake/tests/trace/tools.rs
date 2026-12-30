//! 記録して再生する道具。

use kome::{Budget, Duration, Limits};
use proptest::prelude::*;
use sake_host_fake::{Behavior, CancelPolicy, FakeHost, Timing};
use sake::host::StorageError;
use sake::run::{Options, Outcome, Reference};
use sake_trace::{ReplayError, Trace, text};
use sake_testkit::HEADLESS_DATA;

pub fn host(behavior: Behavior) -> FakeHost {
    let mut host = FakeHost::new(behavior);
    host.add_file("data.txt", HEADLESS_DATA);
    host
}

pub fn record(exe: &[u8], behavior: Behavior, options: Options) -> (Outcome, Trace) {
    let (outcome, trace, _) = sake_windows::trace::record(host(behavior), &mut Reference, exe, options);
    (outcome, trace)
}

/// テキストに書いて読み戻し、再生する。
pub fn round_trip(exe: &[u8], trace: &Trace, options: Options) -> Result<Outcome, ReplayError> {
    let written = text::write(trace);
    let parsed = text::parse(&written)?;
    assert_eq!(&parsed, trace, "テキストを通すと記録が変わった");
    assert_eq!(text::write(&parsed), written);
    sake_windows::trace::replay(&parsed, &mut Reference, exe, options)
}

pub fn behaviors() -> impl Strategy<Value = Behavior> {
    let fail = proptest::option::of(proptest::sample::select(StorageError::ALL.to_vec()));
    // ホストが止める命令の数 (0 は最初から止める)。
    let halt = proptest::option::weighted(0.2, prop_oneof![Just(0u64), 1u64..200_000]);
    (0u64..20_000_000, any::<bool>(), proptest::option::of(1u32..32), any::<bool>(), 0u64..2_000, any::<bool>(), fail, halt).prop_map(
        |(latency, unannounced, chunk, duplicate, step_cost, ignore, fail, halt_after)| Behavior {
            latency: Duration::from_nanos(latency),
            timing: if unannounced { Timing::Unannounced } else { Timing::Announced },
            chunk,
            fail,
            cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
            duplicate,
            step_cost: Duration::from_nanos(step_cost),
            halt_after,
            wall: Behavior::WALL,
        },
    )
}

pub fn options(quantum: u64) -> Options {
    Options { limits: Limits::DEFAULT.with_quantum(Budget::new(quantum)), ..Options::default() }
}
