//! `sched_setscheduler`・`sched_getparam` などの判断 (Linux 6.8 の kernel/sched/syscalls.c)。順番の決め方は `SCHED_NORMAL` だけ。

use crate::errno::Errno;
use crate::sched_attr::Declined;

/// `SCHED_NORMAL`。
const NORMAL: u32 = 0;
/// `SCHED_FIFO`。
const FIFO: u32 = 1;
/// `SCHED_RR`。
const ROUND_ROBIN: u32 = 2;
/// `SCHED_BATCH`。
const BATCH: u32 = 3;
/// `SCHED_IDLE`。
const IDLE: u32 = 5;
/// `SCHED_DEADLINE`。
const DEADLINE: u32 = 6;
/// `SCHED_RESET_ON_FORK`。`sched_setscheduler` の決め方に足せる旗。
const RESET_ON_FORK: u32 = 0x4000_0000;
/// 実時間の優先度の上限 (`MAX_RT_PRIO - 1`)。
const HIGHEST_PRIORITY: u32 = 99;

/// 順番の決め方と優先度を問うか替える呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Query {
    /// `sched_setparam`。
    SetParameter,
    /// `sched_getparam`。
    Parameter,
    /// `sched_setscheduler`。
    SetScheduler,
    /// `sched_getscheduler`。
    Scheduler,
    /// `sched_get_priority_max`。
    Highest,
    /// `sched_get_priority_min`。
    Lowest,
}

/// 呼んだ利用者と、相手の利用者。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Users {
    /// 呼んだ利用者。
    pub caller: u32,
    /// 相手の利用者。
    pub target: u32,
}

impl Users {
    /// 相手を替えられるか (root か、相手の利用者)。
    const fn owns(self) -> bool {
        self.caller == 0 || self.caller == self.target
    }
}

/// `sched_get_priority_max` と `sched_get_priority_min` の範囲。
///
/// # 契約
/// - 拒む: 知らない決め方は EINVAL
/// - 後: 実時間の決め方は 1 から 99、他は 0 だけ @test(sake-linux-core sched_policy::tests::ranges_are_what_linux_reports)
pub const fn priorities(policy: u32) -> Result<(u32, u32), Errno> {
    match policy {
        FIFO | ROUND_ROBIN => Ok((1, HIGHEST_PRIORITY)),
        NORMAL | BATCH | IDLE | DEADLINE => Ok((0, 0)),
        _ => Err(Errno::Invalid),
    }
}

/// `sched_setparam` で優先度を `priority` にする判断。今の決め方は `SCHED_NORMAL`。
///
/// # 契約
/// - 拒む: 0 でない優先度は EINVAL、相手を替えられなければ EPERM
pub const fn parameter(priority: u32, users: Users) -> Result<(), Errno> {
    if priority != 0 {
        return Err(Errno::Invalid);
    }
    if users.owns() { Ok(()) } else { Err(Errno::NotPermitted) }
}

/// `sched_setscheduler` の決め方と優先度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// 決め方 (`SCHED_RESET_ON_FORK` の旗を含む)。
    pub policy: u32,
    /// `sched_param` の優先度。
    pub priority: u32,
}

/// `sched_setscheduler` の判断。成功すれば決め方は `SCHED_NORMAL` のまま。
///
/// # 契約
/// - 拒む: 知らない決め方、決め方に合わない優先度、実行時間の無い `SCHED_DEADLINE` は EINVAL。特権の無い利用者の実時間の決め方
///   (`RLIMIT_RTPRIO` は 0) と、相手を替えられない利用者は EPERM。`SCHED_NORMAL` の他と旗は `Unhandled` @test(sake-linux-core sched_policy::tests::only_the_normal_policy_is_set)
pub const fn scheduler(Wanted { policy, priority }: Wanted, users: Users) -> Result<(), Declined> {
    let chosen = policy & !RESET_ON_FORK;
    let realtime = chosen == FIFO || chosen == ROUND_ROBIN;
    if priorities(chosen).is_err() || chosen == DEADLINE || priority > HIGHEST_PRIORITY || realtime != (priority != 0) {
        return Err(Declined::Error(Errno::Invalid));
    }
    if (realtime && users.caller != 0) || !users.owns() {
        return Err(Declined::Error(Errno::NotPermitted));
    }
    if chosen != NORMAL || policy != chosen { Err(Declined::Unhandled) } else { Ok(()) }
}

#[cfg(test)]
mod tests;
