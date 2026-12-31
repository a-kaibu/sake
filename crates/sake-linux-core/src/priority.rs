//! nice 値の判断: `getpriority`・`setpriority` の相手と答え、順番の長さの重み。

use crate::errno::Errno;
use crate::ioprio::IoPriority;

/// 一番高い優先度の nice 値。
const LOWEST: i32 = -20;
/// 一番低い優先度の nice 値。
const HIGHEST: i32 = 19;
/// nice 値 0 の重み (NICE_0_LOAD)。
const NORMAL_WEIGHT: u64 = 1024;
/// nice 値 -20 から 19 の重み (kernel/sched/core.c の sched_prio_to_weight)。
const WEIGHTS: [u64; 40] = [
    88761, 71755, 56483, 46273, 36291, 29154, 23254, 18705, 14949, 11916, 9548, 7620, 6100, 4904, 3906, 3121, 2501, 1991, 1586, 1277, 1024, 820, 655, 526, 423, 335, 272, 215, 172, 137, 110, 87, 70, 56, 45, 36, 29, 23, 18, 15,
];

/// 一つのプロセスの nice 値。-20 から 19。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Niceness(i8);

impl Niceness {
    /// `value` に一番近い nice 値。
    ///
    /// # 契約
    /// - 後: -20 から 19 に収めた値 @test(sake-linux-core priority::tests::values_are_held_in_range)
    #[must_use]
    pub fn clamped(value: i32) -> Niceness {
        // (-20 から 19 は下の 8 ビットに収まる)
        let [low, ..] = value.clamp(LOWEST, HIGHEST).to_le_bytes();
        Niceness(i8::from_le_bytes([low]))
    }

    /// nice 値。
    #[must_use]
    pub const fn value(self) -> i8 {
        self.0
    }

    /// `getpriority` の答えと `RLIMIT_NICE` の数え方 (20 - nice)。
    ///
    /// # 契約
    /// - 後: 1 から 40 @test(sake-linux-core priority::tests::values_are_held_in_range)
    #[must_use]
    pub fn rank(self) -> u64 {
        // (1 から 40)
        20_i32.saturating_sub(self.0.into()).unsigned_abs().into()
    }

    /// nice 値 0 の順番の長さが `base` のときの、この値の順番の長さ。
    ///
    /// # 契約
    /// - 後: 重みに比例し、1 以上 @test(sake-linux-core priority::tests::nicer_processes_get_shorter_turns)
    #[must_use]
    pub fn slice(self, base: u64) -> u64 {
        for (nice, weight) in (LOWEST..).zip(WEIGHTS) {
            if nice == i32::from(self.0) {
                return (base.saturating_mul(weight) / NORMAL_WEIGHT).max(1);
            }
        }
        base.max(1)
    }
}

/// `getpriority`・`setpriority` の相手の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// プロセス (PRIO_PROCESS)。
    Process(u32),
    /// プロセスグループ (PRIO_PGRP)。
    Group(u32),
    /// 使う人 (PRIO_USER)。
    User(u32),
}

/// 相手を指す二つの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named {
    /// 指し方。
    pub which: u32,
    /// 番号。0 は呼んだプロセスのもの。
    pub who: u32,
}

impl Which {
    /// 引数 `named` の指す相手。番号の 0 は呼んだプロセス `caller` のもの。
    ///
    /// # 契約
    /// - 拒む: `which` が 0 から 2 の外なら EINVAL
    /// - 後: 指す相手 @test(sake-linux-core priority::tests::zero_names_the_caller)
    pub const fn numbered(Named { which, who }: Named, caller: &Holder) -> Result<Which, Errno> {
        match (which, who) {
            (0, 0) => Ok(Which::Process(caller.process)),
            (0, process) => Ok(Which::Process(process)),
            (1, 0) => Ok(Which::Group(caller.group)),
            (1, group) => Ok(Which::Group(group)),
            (2, 0) => Ok(Which::User(caller.user)),
            (2, user) => Ok(Which::User(user)),
            _ => Err(Errno::Invalid),
        }
    }

    /// `holder` が指す相手に入るか。
    ///
    /// # 契約
    /// - 後: 番号・グループ・使う人の一致 @test(sake-linux-core priority::tests::zero_names_the_caller)
    #[must_use]
    pub const fn covers(self, holder: &Holder) -> bool {
        match self {
            Which::Process(process) => holder.process == process,
            Which::Group(group) => holder.group == group,
            Which::User(user) => holder.user == user,
        }
    }
}

/// nice 値を持つ一つのプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holder {
    /// プロセスの番号。
    pub process: u32,
    /// プロセスグループ。
    pub group: u32,
    /// 使う人。
    pub user: u32,
    /// nice 値。
    pub niceness: Niceness,
    /// I/O の優先度。
    pub io: IoPriority,
}

/// `getpriority` の答え。
///
/// # 契約
/// - 拒む: 指す相手が居なければ ESRCH
/// - 後: 指す相手の中で一番大きい 20 - nice @test(sake-linux-core priority::tests::the_answer_is_the_strongest)
pub fn strongest(holders: &[Holder], which: Which) -> Result<u64, Errno> {
    let mut best = None;
    for holder in holders {
        if which.covers(holder) {
            best = best.max(Some(holder.niceness.rank()));
        }
    }
    best.ok_or(Errno::NoProcess)
}

/// 使う人 `user` が、`holder` の nice 値を `wanted` にしてよいか。ユーザー 0 はいつもよい (RLIMIT_NICE は 0)。
///
/// # 契約
/// - 拒む: 他の使う人のものなら EPERM、下げるなら EACCES
/// - 後: よければ成功 @test(sake-linux-core priority::tests::only_the_superuser_raises_priority)
pub fn permitted(user: u32, holder: &Holder, wanted: Niceness) -> Result<(), Errno> {
    let privileged = user == 0;
    if !privileged && user != holder.user {
        Err(Errno::NotPermitted)
    } else if !privileged && wanted < holder.niceness {
        Err(Errno::Access)
    } else {
        Ok(())
    }
}

/// `setpriority` で、使う人 `user` が指す相手の nice 値を変える。返すのは、変えるプロセスの番号と答え。
///
/// # 契約
/// - 後: 変えてよい相手は全て変える。答えは、相手が居なければ ESRCH、断った相手があれば最後の理由、他は成功 @test(sake-linux-core priority::tests::the_allowed_ones_change)
pub fn change(holders: &[Holder], user: u32, which: Which, wanted: Niceness) -> (Vec<u32>, Result<(), Errno>) {
    let (mut changed, mut refused, mut found) = (Vec::new(), None, false);
    for holder in holders {
        if which.covers(holder) {
            found = true;
            match permitted(user, holder, wanted) {
                Ok(()) => changed.push(holder.process),
                Err(errno) => refused = Some(errno),
            }
        }
    }
    let answer = match refused {
        Some(errno) => Err(errno),
        None if found => Ok(()),
        None => Err(Errno::NoProcess),
    };
    (changed, answer)
}

#[cfg(test)]
pub(crate) mod tests;
