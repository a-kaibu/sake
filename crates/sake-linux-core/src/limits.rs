//! カーネルの決まった上限と、プロセスの資源の上限。

use crate::errno::Errno;

/// 一つのプロセスの持てる補助のグループの数の上限 (NGROUPS_MAX)。
pub const SUPPLEMENTARY_GROUPS_MAX: u32 = 65536;

/// 上限が無い (`RLIM_INFINITY`)。
pub const UNLIMITED: u64 = u64::MAX;
/// 資源の数 (`RLIM_NLIMITS`)。
pub const RESOURCES: usize = 16;
/// スタックの資源の番号 (`RLIMIT_STACK`)。
pub const STACK: u32 = 3;
/// 記述子の数の資源の番号 (`RLIMIT_NOFILE`)。
pub const DESCRIPTOR_COUNT: u32 = 7;
/// 記述子の数の上限として置ける最大 (`fs.nr_open`)。
pub const MOST_DESCRIPTORS: u64 = 1024 * 1024;
/// 待っているシグナルの数の上限 (`RLIMIT_SIGPENDING`)。メモリが 4 GiB の機械の既定。
pub const SIGNALS: u64 = 16_384;
/// コア・置いている大きさ・ファイルの鍵の資源の番号。
mod cpu;
pub use cpu::{CPU_TIME, Overrun};
mod memory;
mod listed;
pub use memory::{DATA, MemoryLimit, SPACE};

/// ファイルの大きさの資源の番号 (`RLIMIT_FSIZE`)。
pub const FILE_SIZE: u32 = 1;
const CORE: u32 = 4;
const RESIDENT: u32 = 5;
const LOCKS: u32 = 10;
/// 同じ利用者のプロセスとスレッドの数の資源の番号 (`RLIMIT_NPROC`)。
pub const PROCESS_COUNT: u32 = 6;
/// 固定してよいメモリの量の資源の番号 (`RLIMIT_MEMLOCK`)。
pub const LOCKED_MEMORY: u32 = 8;
/// スタックの上限の既定 (`_STK_LIM`)。
const DEFAULT_STACK: u64 = 8 * 1024 * 1024;
/// 引数と環境の合計の、上限の下の端 (`ARG_MAX`) と上の端 (`_STK_LIM` の 4 分の 3)。
const ARGUMENTS_LEAST: u64 = 128 * 1024;
const ARGUMENTS_MOST: u64 = DEFAULT_STACK / 4 * 3;
/// 下へ伸びるスタックの下の隙間と、番地の置き始めより上に残す最小。
const STACK_GUARD: u64 = 1024 * 1024;
const LEAST_ABOVE_MAPPINGS: u64 = 128 * 1024 * 1024;
const PAGE: u64 = 4096;

/// 上限の無いスタックでの、新しい対応づけの置き方 (CPU の種類で違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlimited {
    /// 上限のあるスタックと同じく、上から下へ置く (x86)。
    TopDown,
    /// 下から上へ置く (Arm64)。
    BottomUp,
}

/// 一つのプロセスのスタックの今の上限 (`RLIMIT_STACK`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackLimit(u64);

impl Default for StackLimit {
    fn default() -> StackLimit {
        StackLimit(DEFAULT_STACK)
    }
}

impl StackLimit {
    /// スタックが伸びられる最も大きいバイト数。
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }

    /// 実行するファイルに渡せる、引数と環境の合計のバイト数。
    ///
    /// # 契約
    /// - 後: 上限の 4 分の 1 を 128 KiB から 6 MiB の間にした値で、上限より大きくない @test(sake-linux-core limits::tests::the_stack_limit_places_things_like_linux)
    #[must_use]
    pub fn argument_bytes(self) -> u64 {
        (self.0 / 4).clamp(ARGUMENTS_LEAST, ARGUMENTS_MOST).min(self.0)
    }

    /// この上限で実行を始めたプロセスの、新しい対応づけを下へ置き始める番地。上から下へ置かないなら 0。`task_end` は利用者の番地の終わり。
    ///
    /// # 契約
    /// - 後: `task_end` から、上限と下の隙間 1 MiB の和 (128 MiB から `task_end` の 6 分の 5 の間) を引いた所を、ページの境へ上げた番地 @test(sake-linux-core limits::tests::the_stack_limit_places_things_like_linux)
    #[must_use]
    pub fn mappings_top(self, task_end: u64, unlimited: Unlimited) -> u64 {
        if self.0 == UNLIMITED && unlimited == Unlimited::BottomUp {
            return 0;
        }
        let most = (task_end / 6).saturating_mul(5);
        let top = task_end.saturating_sub(self.0.saturating_add(STACK_GUARD).max(LEAST_ABOVE_MAPPINGS).min(most));
        (top.saturating_add(PAGE - 1) / PAGE).saturating_mul(PAGE).min(task_end)
    }
}

/// 一つの資源の、今の上限と上げられる上限。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limit {
    /// 今の上限。
    pub soft: u64,
    /// 上げられる上限。
    pub hard: u64,
}

/// 資源 `resource` の既定。無い資源なら `None`。
///
/// # 契約
/// - 後: メモリが 4 GiB の機械の Linux の既定 @test(sake-linux::native processes_behave_like_linux)
#[must_use]
pub const fn default_limit(resource: u32) -> Option<Limit> {
    let (soft, hard) = match resource {
        // CPU の時間、ファイルの大きさ、データ、置いている大きさ、番地の範囲、ファイルの鍵、実時間の CPU の時間。
        0..=2 | 5 | 9 | 10 | 15 => (UNLIMITED, UNLIMITED),
        // スタック。
        3 => (DEFAULT_STACK, UNLIMITED),
        // コア。
        4 => (0, UNLIMITED),
        // プロセスの数、待っているシグナルの数。
        6 | 11 => (SIGNALS, SIGNALS),
        // 記述子の数。
        7 => (1024, 4096),
        // 留めるメモリ。
        8 => (8 * 1024 * 1024, 8 * 1024 * 1024),
        // 伝言の待ち行列。
        12 => (819_200, 819_200),
        // 優先度。
        13 | 14 => (0, 0),
        _ => return None,
    };
    Some(Limit { soft, hard })
}

/// 上限を替えられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declined {
    /// Linux が断る。
    Errno(Errno),
    /// 守らせていない資源の今の上限を替える。
    Unenforced,
}

/// 一つのプロセスの資源の上限。写した子が継ぎ、実行するファイルを入れ替えても残る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits([Limit; RESOURCES]);

impl Default for Limits {
    fn default() -> Limits {
        let mut all = [Limit { soft: 0, hard: 0 }; RESOURCES];
        for (resource, limit) in (0_u32..).zip(all.iter_mut()) {
            if let Some(default) = default_limit(resource) {
                *limit = default;
            }
        }
        Limits(all)
    }
}

impl Limits {
    /// 資源 `resource` の上限。無い資源なら `None`。
    #[must_use]
    pub fn get(&self, resource: u32) -> Option<Limit> {
        self.0.get(usize::try_from(resource).ok()?).copied()
    }

    /// スタックの今の上限。
    #[must_use]
    pub const fn stack(&self) -> StackLimit {
        let [_, _, _, stack, ..] = self.0;
        StackLimit(stack.soft)
    }

    /// メモリの今の上限。
    #[must_use]
    pub const fn memory(&self) -> MemoryLimit {
        let [_, _, data, _, _, _, _, _, _, space, ..] = self.0;
        MemoryLimit::new(space.soft, data)
    }

    /// 利用者の持てるプロセスとスレッドの数の今の上限。
    #[must_use]
    pub const fn processes(&self) -> u64 {
        let [.., count, _, _, _, _, _, _, _, _, _] = self.0;
        count.soft
    }

    /// 固定してよいメモリの今の上限。
    #[must_use]
    pub const fn locked_memory(&self) -> u64 {
        let [.., last, _, _, _, _, _, _, _] = self.0;
        last.soft
    }

    /// 資源 `resource` の上限を `wanted` にする。特権 (ユーザー 0) があれば `privileged`。
    ///
    /// # 契約
    /// - 拒む: 無い資源か、今の上限が上げられる上限より大きければ EINVAL、記述子の数の上げられる上限が `fs.nr_open` より大きいか、特権の無いまま上げられる上限を上げれば EPERM。
    ///   守らせていない資源の今の上限を替えるのは `Declined::Unenforced`
    /// - 後: 資源の上限は `wanted` @test(sake-linux-core limits::tests::limits_change_like_linux)
    pub fn set(&mut self, resource: u32, wanted: Limit, privileged: bool) -> Result<(), Declined> {
        let at = usize::try_from(resource).map_err(|_| Declined::Errno(Errno::Invalid))?;
        let Some(held) = self.0.get_mut(at) else { return Err(Declined::Errno(Errno::Invalid)) };
        if wanted.soft > wanted.hard {
            return Err(Declined::Errno(Errno::Invalid));
        }
        if resource == DESCRIPTOR_COUNT && wanted.hard > MOST_DESCRIPTORS || wanted.hard > held.hard && !privileged {
            return Err(Declined::Errno(Errno::NotPermitted));
        }
        // (CPU の時間とプロセスの数とファイルとデータとスタックと番地の範囲と固定するメモリの大きさと、記述子の数は守らせる。置いている大きさとファイルの鍵の数は、Linux も見ない。コアは出さないので 0 だけ)
        let enforced = matches!(resource, CPU_TIME | PROCESS_COUNT | FILE_SIZE | DATA | SPACE | STACK | DESCRIPTOR_COUNT | RESIDENT | LOCKS | LOCKED_MEMORY) || (resource == CORE && wanted.soft == 0);
        if wanted.soft != held.soft && !enforced {
            return Err(Declined::Unenforced);
        }
        *held = wanted;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
