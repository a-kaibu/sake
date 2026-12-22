//! 時計だけを読んで回すスレッドの時刻は進み、スレッドの間で戻らない (guest/clockspin.c、Windows 実機の golden)。
//!
//! sake の kernelbase.dll の GetTickCount と timeGetTime は、互換層がスレッドを実行する前にスレッド環境へ置いた値を
//! 境界を出ずに返す (crates/sake/src/win/userland.rs の `show_clock`)。回すだけで時刻が進むには、命令ごとに時刻の
//! 進むホスト (step_cost が正) が要る。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;
#[cfg(test)]
#[path = "common/translate.rs"]
mod translate;

use proptest::prelude::*;
use sake::end::End;
use sake::run::{Options, Program};
use sake_host_fake::Behavior;
use sake_testkit::{CLOCKSPIN, CLOCKSPIN_EXIT, CLOCKSPIN_GOLDEN};
use sake_wasm::dispatch::Limits;

/// 命令一つごとに `nanos` ナノ秒進むホスト。
fn stepping(nanos: u64) -> Behavior {
    Behavior { step_cost: kome::Duration::from_nanos(nanos), ..Behavior::default() }
}

const fn program() -> Program<'static> {
    Program::exe(CLOCKSPIN)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    /// 時刻の進み方の違うどのホストでも、どのスレッドも自分の実行の時刻を読む (止まらず、戻らず、最後のエラーを
    /// 変えない)。
    #[test]
    fn every_thread_reads_the_clock_of_its_own_slice(nanos in 50u64..20_000) {
        prop_assert_eq!(scenario::matches_windows(program(), CLOCKSPIN_GOLDEN, CLOCKSPIN_EXIT, stepping(nanos)), Ok(()));
    }
}

/// 翻訳した実行でも参照の実行器と同じに時刻が進み、時計を読んで回す間は互換層へ入らない。
#[test]
fn translated_clock_loops_stay_in_the_guest() {
    let (outcome, seen, jit) = translate::same(program(), stepping(100), Options::default(), Limits::DEFAULT);
    assert_eq!(outcome.end, End::Exited { code: CLOCKSPIN_EXIT, exception: None });
    assert_eq!(seen.stdout, CLOCKSPIN_GOLDEN);
    // 時計を読むたびに互換層へ出入りすると、ブロックの呼び出しは回した数 (数万) に比例する。
    let calls = jit.stats().calls;
    assert!(calls < 1_000, "時計を読んで回す間も互換層へ出入りしている: ブロックの呼び出し {calls} 回");
}
