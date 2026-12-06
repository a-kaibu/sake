//! 失敗しない偽のホストの振る舞い (headless.rs と translated.rs が使う)。

use kome::Duration;
use proptest::prelude::*;
use sake::host::WallClock;
use sake::host::fake::{Behavior, CancelPolicy, Timing};

/// どの遅れ・終端の時刻を前もって答えるか・転送の長さ・重複・実行の速さ・取り消しへの応じ方・壁時計 (1970 年から 2038 年 1 月 (32 ビットの
/// time_t で表せる範囲)、UTC から -14 時間から +12 時間の地方時) でも、失敗しない振る舞い。
pub fn behaviors() -> impl Strategy<Value = Behavior> {
    (0u64..20_000_000, any::<bool>(), proptest::option::of(1u32..32), any::<bool>(), 0u64..2_000, any::<bool>(), 0u64..2_147_000_000, -56i32..=48).prop_map(
        |(latency, unannounced, chunk, duplicate, step_cost, ignore, seconds, quarters)| Behavior {
            latency: Duration::from_nanos(latency),
            timing: if unannounced { Timing::Unannounced } else { Timing::Announced },
            chunk,
            fail: None,
            cancel: if ignore { CancelPolicy::Ignore } else { CancelPolicy::Honor },
            duplicate,
            step_cost: Duration::from_nanos(step_cost),
            halt_after: None,
            wall: WallClock { utc: WallClock::EPOCH_1970.saturating_add(seconds.saturating_mul(10_000_000)), bias: quarters.saturating_mul(15) },
        },
    )
}
