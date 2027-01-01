//! CPU の時間の上限 (`RLIMIT_CPU`)。

use super::{Limits, UNLIMITED};

/// CPU の時間の資源の番号 (`RLIMIT_CPU`)。
pub const CPU_TIME: u32 = 0;
/// 一秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// CPU の時間が上限を超えた時に起こること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overrun {
    /// 今の上限を超えた (SIGXCPU)。
    Warn,
    /// 上げられる上限を超えた (SIGKILL)。
    Kill,
}

impl Limits {
    /// `used` ナノ秒の CPU の時間を使ったプロセスに起こること。今の上限を超えたら、次に知らせるのは 1 秒後にする。
    ///
    /// # 契約
    /// - 後: 今の上限が無ければ何も起きない。上げられる上限を超えれば `Kill`、今の上限を超えれば `Warn` で今の上限は 1 秒増える @test(sake-linux-core limits::tests::cpu_time_overruns_like_linux)
    pub const fn charge(&mut self, used: u64) -> Option<Overrun> {
        let [cpu, ..] = &mut self.0;
        if cpu.soft == UNLIMITED {
            return None;
        }
        if cpu.hard != UNLIMITED && used >= cpu.hard.saturating_mul(SECOND) {
            return Some(Overrun::Kill);
        }
        if used < cpu.soft.saturating_mul(SECOND) {
            return None;
        }
        cpu.soft = cpu.soft.saturating_add(1);
        Some(Overrun::Warn)
    }
}
