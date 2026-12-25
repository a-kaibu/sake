//! 計算したスレッドには CPU の時間が付き、眠っていたスレッドには付かない (guest/cputime.c、Windows 実機の golden)。
//!
//! sake は、kome の時刻が進んだときに実行していたスレッドに時間を付ける。計算するだけで時刻が進むには、命令ごとに
//! 時刻の進むホスト (step_cost が正) が要る。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

use sake::run::Program;
use sake_host_fake::Behavior;
use sake_testkit::{CPUTIME, CPUTIME_EXIT, CPUTIME_GOLDEN};

/// 計算したスレッドにだけ CPU の時間が、割り込みの間隔の倍数で付く。
#[test]
fn computing_threads_are_charged_the_cpu_time() {
    let stepping = Behavior { step_cost: kome::Duration::from_nanos(1_000), ..Behavior::default() };
    assert_eq!(scenario::matches_windows(Program::exe(CPUTIME), CPUTIME_GOLDEN, CPUTIME_EXIT, stepping), Ok(()));
}
