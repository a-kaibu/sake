//! 失敗しない偽のホストの振る舞い (headless.rs と translated.rs が使う)。

use kome::Duration;
use proptest::prelude::*;
use sake::host::fake::{Behavior, CancelPolicy};

/// どの遅れ・転送の長さ・重複・実行の速さ・取り消しへの応じ方でも、失敗しない振る舞い。
pub fn behaviors() -> impl Strategy<Value = Behavior> {
    (0u64..20_000_000, proptest::option::of(1u32..32), any::<bool>(), 0u64..2_000, any::<bool>()).prop_map(
        |(latency, chunk, duplicate, step_cost, ignore)| Behavior {
            latency: Duration::from_nanos(latency),
            chunk,
            fail: None,
            cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
            duplicate,
            step_cost: Duration::from_nanos(step_cost),
            halt_after: None,
        },
    )
}
