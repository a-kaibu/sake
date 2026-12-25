//! 機械全体の様子: 負荷の平均と、`sysinfo` の並び。

/// 負荷の平均を取る間隔のナノ秒 (LOAD_FREQ = 5 * HZ + 1、HZ は 250)。
pub const PERIOD: u64 = 5_004_000_000;
/// 負荷の固定小数点の 1 (FIXED_1)。
const ONE: u64 = 1 << 11;
/// 1 分・5 分・15 分の平均の減り方 (`include/linux/sched/loadavg.h` の EXP_1・EXP_5・EXP_15)。
const DECAY: [u64; 3] = [1884, 2014, 2037];
/// ページの大きさ。
const PAGE: u64 = 4096;
/// 1 秒のナノ秒。
const SECOND: u64 = 1_000_000_000;

/// 1 分・5 分・15 分の負荷の平均 (固定小数点) と、次に取る時刻。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    levels: [u64; 3],
    due: u64,
}

/// 一回分の平均 (`calc_load`)。
const fn step(level: u64, decay: u64, active: u64) -> u64 {
    let target = active.saturating_mul(ONE);
    let rounding = if target >= level { ONE - 1 } else { 0 };
    level.saturating_mul(decay).saturating_add(target.saturating_mul(ONE.saturating_sub(decay))).saturating_add(rounding) / ONE
}

impl Load {
    /// 時刻 `now` に始まる、負荷の無い機械。
    #[must_use]
    pub const fn new(now: u64) -> Load {
        Load { levels: [0; 3], due: now.saturating_add(PERIOD) }
    }

    /// `now` までの間、動けるものが `active` 個だったとして、過ぎた回の平均を取る。
    ///
    /// # 契約
    /// - 後: 間隔を過ぎた回の数だけ `calc_load` を行う @test(sake-linux-core system::tests::load_is_taken_every_period)
    ///
    /// 篩型で絞らない: 時刻と数はどの値でも
    pub fn advance(&mut self, now: u64, active: u64) {
        while self.due <= now {
            let before = self.levels;
            for (level, decay) in self.levels.iter_mut().zip(DECAY) {
                *level = step(*level, decay, active);
            }
            self.due = if before == self.levels {
                // (変わらなくなれば、残りの回も同じ)
                let missed = now.saturating_sub(self.due) / PERIOD;
                self.due.saturating_add(missed.saturating_add(1).saturating_mul(PERIOD))
            } else {
                self.due.saturating_add(PERIOD)
            };
        }
    }

    /// 今の平均 (固定小数点、1 は 2048)。
    #[must_use]
    pub const fn levels(&self) -> [u64; 3] {
        self.levels
    }
}

/// `sysinfo` の語の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    /// i386 (64 ビットのカーネルの互換の呼び出し)。
    Narrow,
    /// 64 ビット。
    Long,
}

/// `sysinfo` の答える様子。量はバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct System {
    /// 起動からのナノ秒。
    pub uptime: u64,
    /// 負荷の平均 ([`Load::levels`])。
    pub loads: [u64; 3],
    /// 全ての主記憶。
    pub total: u64,
    /// 空いた主記憶。
    pub free: u64,
    /// 分け合っている主記憶 (tmpfs と共有の対応づけ)。
    pub shared: u64,
    /// スレッドの数。
    pub processes: u64,
}

impl System {
    /// `struct sysinfo` の並び。スワップと上位の主記憶と読み書きの蓄えは持たない。
    ///
    /// # 契約
    /// - 後: 起動からの秒は切り上げ。32 ビットの語で主記憶の量が収まらなければ、量はページの数で単位は 4096 @test(sake-linux-core system::tests::records_can_be_read_back)
    ///
    /// 篩型で絞らない: 様子はどの値でも (欄に並べるだけ)
    #[must_use]
    pub fn record(&self, words: Words) -> Vec<u8> {
        let seconds = self.uptime.div_ceil(SECOND);
        // (平均は 16 ビットの小数部で答える: SI_LOAD_SHIFT)
        let loads = self.loads.map(|level| level << 5);
        // (単位は 2 の冪。指数はページなら 12)
        let shift = match words {
            Words::Narrow if self.total > u64::from(u32::MAX) => PAGE.trailing_zeros(),
            Words::Narrow | Words::Long => 0,
        };
        let memory = [self.total, self.free, self.shared, 0, 0, 0].map(|bytes| bytes >> shift);
        let processes = self.processes.to_le_bytes();
        let count = [processes[0], processes[1]];
        let unit = (1_u32 << shift).to_le_bytes();
        match words {
            Words::Narrow => {
                let narrow = |value: u64| {
                    let [a, b, c, d, ..] = value.to_le_bytes();
                    [a, b, c, d]
                };
                let mut bytes = narrow(seconds).to_vec();
                bytes.extend(loads.map(narrow).concat());
                bytes.extend(memory.map(narrow).concat());
                bytes.extend(count);
                bytes.extend([0; 2]);
                bytes.extend([0; 8]);
                bytes.extend(unit);
                bytes.resize(64, 0);
                bytes
            }
            Words::Long => {
                let mut bytes = seconds.to_le_bytes().to_vec();
                bytes.extend(loads.map(u64::to_le_bytes).concat());
                bytes.extend(memory.map(u64::to_le_bytes).concat());
                bytes.extend(count);
                bytes.extend([0; 6]);
                bytes.extend([0; 16]);
                bytes.extend(unit);
                bytes.resize(112, 0);
                bytes
            }
        }
    }
}

#[cfg(test)]
mod tests;
