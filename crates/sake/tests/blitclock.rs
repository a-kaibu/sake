//! 互換層の中で時間を使う呼び出し (描画、小さな API の繰り返し) の間も時刻が進む (guest/blitclock.c)。
//!
//! 時刻が命令の数でしか進まないと、呼び出しを繰り返すゲストの QueryPerformanceCounter は何度読んでも同じになり、
//! 時間を計って速さを決めるアプリの動きが変わる。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

use proptest::prelude::*;
use sake::run::Program;
use sake_host_fake::Behavior;
use sake_testkit::{BLITCLOCK, BLITCLOCK_EXIT, BLITCLOCK_GOLDEN};

proptest! {
    #![proptest_config(ProptestConfig { cases: 8, ..ProptestConfig::default() })]

    /// 命令一つの時間が短いホストでも、呼び出しを繰り返す間に時刻が進む。
    #[test]
    fn the_counter_advances_while_the_host_does_the_work(nanos in 100u64..2_000) {
        let behavior = Behavior { step_cost: kome::Duration::from_nanos(nanos), ..Behavior::default() };
        prop_assert_eq!(scenario::matches_windows(Program::exe(BLITCLOCK), BLITCLOCK_GOLDEN, BLITCLOCK_EXIT, behavior), Ok(()));
    }
}
