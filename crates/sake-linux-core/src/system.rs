//! 機械全体の様子: 負荷の平均と、`sysinfo` の並びと、`/proc` の `meminfo`・`uptime`・`loadavg`。

use core::ffi::CStr;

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

/// 平均に入れる、過ぎた時間。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passed {
    /// 今の時刻。
    pub now: u64,
    /// それまでの間に動けたものの数。
    pub active: u64,
}

impl Load {
    /// 時刻 `now` に始まる、負荷の無い機械。
    #[must_use]
    pub const fn new(now: u64) -> Load {
        Load { levels: [0; 3], due: now.saturating_add(PERIOD) }
    }

    /// `passed` の間に過ぎた回の平均を取る。
    ///
    /// # 契約
    /// - 後: 間隔を過ぎた回の数だけ `calc_load` を行う @test(sake-linux-core system::tests::load_is_taken_every_period)
    pub fn advance(&mut self, passed: Passed) {
        while self.due <= passed.now {
            let before = self.levels;
            for (level, decay) in self.levels.iter_mut().zip(DECAY) {
                *level = step(*level, decay, passed.active);
            }
            self.due = if before == self.levels {
                // (変わらなくなれば、残りの回も同じ)
                let missed = passed.now.saturating_sub(self.due) / PERIOD;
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

/// 主記憶の使い方。量はバイト。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    /// 全ての主記憶。
    pub total: u64,
    /// 空いた主記憶。
    pub free: u64,
    /// 分け合っている主記憶 (tmpfs と共有の対応づけ)。
    pub shared: u64,
    /// プロセスが置いている、分け合わない内容。
    pub private: u64,
    /// プロセスが置いている、共有の対応づけの内容。
    pub mapped: u64,
    /// 約束した量 (書ける対応づけと共有の対応づけの大きさ)。
    pub committed: u64,
}

impl Usage {
    /// `/proc/meminfo`。スワップ、ブロックの装置の蓄え、カーネル自身の使う量は持たない。
    ///
    /// # 契約
    /// - 後: 一行は名前と右に寄せた KiB の数。空きはそのまま使える量 @test(sake-linux-core system::tests::the_texts_can_be_read_back)
    #[must_use]
    pub fn meminfo(&self) -> Vec<u8> {
        let resident = self.private.saturating_add(self.mapped);
        let lines = [
            ("MemTotal", self.total),
            ("MemFree", self.free),
            ("MemAvailable", self.free),
            ("Buffers", 0),
            ("Cached", self.shared),
            ("SwapCached", 0),
            ("Active", resident),
            ("Inactive", 0),
            ("Active(anon)", resident),
            ("Inactive(anon)", 0),
            ("Active(file)", 0),
            ("Inactive(file)", 0),
            ("Unevictable", 0),
            ("Mlocked", 0),
            ("SwapTotal", 0),
            ("SwapFree", 0),
            ("Dirty", 0),
            ("Writeback", 0),
            ("AnonPages", self.private),
            ("Mapped", self.mapped),
            ("Shmem", self.shared),
            ("KReclaimable", 0),
            ("Slab", 0),
            ("SReclaimable", 0),
            ("SUnreclaim", 0),
            ("KernelStack", 0),
            ("PageTables", 0),
            ("CommitLimit", self.total / 2),
            ("Committed_AS", self.committed),
        ];
        let mut text = String::new();
        for (name, bytes) in lines {
            let label = format!("{name}:");
            text.push_str(&format!("{label:<16}{:>8} kB\n", bytes / 1024));
        }
        text.into_bytes()
    }
}

/// 小数点の下 2 桁の数。`hundredths` は 100 分の 1 の数。
fn hundredths(value: u64) -> String {
    format!("{}.{:02}", value / 100, value % 100)
}

/// 起動からの時間。ナノ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran {
    /// 起動からの時間。
    pub uptime: u64,
    /// 全てのプロセスが CPU を使った時間。
    pub busy: u64,
}

/// `/proc/uptime`: 起動からの時間と、CPU の空いていた時間 (CPU は一つ)。
///
/// # 契約
/// - 後: どちらも秒と 100 分の 1 秒。空いていた時間は、起動からの時間から `busy` を引いたもの @test(sake-linux-core system::tests::the_texts_can_be_read_back)
#[must_use]
pub fn uptime(Ran { uptime, busy }: Ran) -> Vec<u8> {
    let centi = |nanos: u64| hundredths(nanos / (SECOND / 100));
    format!("{} {}\n", centi(uptime), centi(uptime.saturating_sub(busy))).into_bytes()
}

/// `/proc/stat` の数え上げ。時間はナノ秒。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted {
    /// 起動からの時間。
    pub uptime: u64,
    /// 全てのプロセスが CPU を使った時間。
    pub busy: u64,
    /// そのうち、nice 値が正のプロセスの時間。
    pub niced: u64,
    /// 起動した時刻 (1970 年からの秒)。
    pub booted: u64,
    /// プロセスを切り替えた回数。
    pub switches: u64,
    /// 始めたプロセスの数。
    pub started: u64,
    /// 動けるプロセスの数。
    pub running: u64,
    /// 割り込めずに待つプロセスの数。
    pub blocked: u64,
}

/// `/proc/stat`: CPU は一つで、時間は利用者の命令と空きだけ。割り込みは無い。
///
/// # 契約
/// - 後: 時間は 100 分の 1 秒の刻み。`cpu` と `cpu0` は同じで、user と nice の和が使った時間 @test(sake-linux-core system::tests::statistics_add_up)
#[must_use]
pub fn statistics(counted: &Counted) -> Vec<u8> {
    let ticks = |nanos: u64| nanos / (SECOND / 100);
    let Counted { uptime, busy, niced, booted, switches, started, running, blocked } = *counted;
    let niced = niced.min(busy);
    let (user, nice, idle) = (ticks(busy.saturating_sub(niced)), ticks(niced), ticks(uptime.saturating_sub(busy)));
    let times = format!("{user} {nice} 0 {idle} 0 0 0 0 0 0");
    format!("cpu  {times}\ncpu0 {times}\nintr 0\nctxt {switches}\nbtime {booted}\nprocesses {started}\nprocs_running {running}\nprocs_blocked {blocked}\nsoftirq 0 0 0 0 0 0 0 0 0 0 0\n").into_bytes()
}

/// `/proc/version`: uname の release `release` と version `build` のカーネル。
///
/// # 契約
/// - 後: 一行 @test(processes_behave_like_linux) @test(sake-linux-core system::tests::the_version_is_one_line)
#[must_use]
pub fn version(release: &CStr, build: &CStr) -> Vec<u8> {
    [b"Linux version ", release.to_bytes(), b" (sake@sake) ", build.to_bytes(), b"\n"].concat()
}

/// 一つのプロセスの持てる補助のグループの数の上限 (NGROUPS_MAX)。
pub const SUPPLEMENTARY_GROUPS_MAX: u32 = 65536;

/// `/proc/sys/kernel` の、名前一つの設定の内容。
///
/// # 契約
/// - 後: `name` と改行 @test(processes_behave_like_linux)
#[must_use]
pub fn setting(name: &CStr) -> Vec<u8> {
    [name.to_bytes(), b"\n"].concat()
}

/// 動いているもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tasks {
    /// 動けるものの数。
    pub runnable: u64,
    /// 全ての数。
    pub total: u64,
    /// 最後に使ったプロセスの番号。
    pub last: u32,
}

/// `/proc/loadavg`: 負荷の平均と、動けるものの数/全ての数と、最後に使ったプロセスの番号。
///
/// # 契約
/// - 後: 平均は 100 分の 1 へ四捨五入した値 @test(sake-linux-core system::tests::the_texts_can_be_read_back)
#[must_use]
pub fn loadavg(loads: [u64; 3], Tasks { runnable, total, last }: Tasks) -> Vec<u8> {
    let [one, five, fifteen] = loads.map(|level| {
        // (Linux は 200 分の 1 を足してから切り捨てる)
        let level = level.saturating_add(ONE / 200);
        format!("{}.{:02}", level / ONE, (level % ONE).saturating_mul(100) / ONE)
    });
    format!("{one} {five} {fifteen} {runnable}/{total} {last}\n").into_bytes()
}

#[cfg(test)]
mod tests;
