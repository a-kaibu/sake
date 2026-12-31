//! カーネルの決まった上限と、プロセスの資源の上限。

use crate::errno::Errno;

/// 一つのプロセスの持てる補助のグループの数の上限 (NGROUPS_MAX)。
pub const SUPPLEMENTARY_GROUPS_MAX: u32 = 65536;

/// 上限が無い (`RLIM_INFINITY`)。
pub const UNLIMITED: u64 = u64::MAX;
/// 資源の数 (`RLIM_NLIMITS`)。
pub const RESOURCES: usize = 16;
/// 記述子の数の資源の番号 (`RLIMIT_NOFILE`)。
pub const DESCRIPTOR_COUNT: u32 = 7;
/// 記述子の数の上限として置ける最大 (`fs.nr_open`)。
pub const MOST_DESCRIPTORS: u64 = 1024 * 1024;
/// 待っているシグナルの数の上限 (`RLIMIT_SIGPENDING`)。メモリが 4 GiB の機械の既定。
pub const SIGNALS: u64 = 16_384;
/// スタックの大きさの資源の番号 (`RLIMIT_STACK`)。
pub const STACK: u32 = 3;
/// 守らせられるスタックの今の上限の最大。これより大きいと、Linux は次に実行するプログラムの mmap の置き場所を下げる
/// (128 MiB から下の隙間の 1 MiB を引いた所)。
const MOST_STACK: u64 = 127 * 1024 * 1024;
/// 引数と環境に使える量の下限 (`ARG_MAX`) と上限 (`_STK_LIM` の 4 分の 3)。
const LEAST_ARGUMENTS: u64 = 128 * 1024;
const MOST_ARGUMENTS: u64 = 6 * 1024 * 1024;
/// コア・置いている大きさ・ファイルの鍵の資源の番号。
const CORE: u32 = 4;
const RESIDENT: u32 = 5;
const LOCKS: u32 = 10;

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
        3 => (8 * 1024 * 1024, UNLIMITED),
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

/// スタックの大きさの今の上限。伸びられる量と、次に実行するプログラムの引数と環境の量を決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StackLimit(u64);

impl StackLimit {
    /// 最初のスタックと、下へ伸びたスタックの大きさの最大。
    #[must_use]
    pub const fn bytes(self) -> u64 {
        self.0
    }

    /// 引数と環境の文字列とその番地に使える量。今の上限の 4 分の 1 を、`ARG_MAX` と 6 MiB の間に収める。
    #[must_use]
    pub fn arguments(self) -> u64 {
        (self.0 / 4).clamp(LEAST_ARGUMENTS, MOST_ARGUMENTS)
    }
}

impl Default for StackLimit {
    fn default() -> StackLimit {
        Limits::default().stack()
    }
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

    /// スタックの大きさの今の上限。
    #[must_use]
    pub const fn stack(&self) -> StackLimit {
        let [_, _, _, stack, ..] = self.0;
        StackLimit(stack.soft)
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
        // (記述子の数とスタックの大きさは守らせる。置いている大きさとファイルの鍵の数は、Linux も見ない。コアは出さないので 0 だけ)
        let enforced = matches!(resource, DESCRIPTOR_COUNT | RESIDENT | LOCKS) || (resource == CORE && wanted.soft == 0) || (resource == STACK && wanted.soft <= MOST_STACK);
        if wanted.soft != held.soft && !enforced {
            return Err(Declined::Unenforced);
        }
        *held = wanted;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
