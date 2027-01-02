//! `sched_getattr`・`sched_setattr` のゲストのメモリとの受け渡し。判断は [`sched_attr`]。

use sake_files::store::Store;
use sake_linux_core::affinity;
use sake_linux_core::ioprio::{self, IoPriority};
use sake_linux_core::priority::{self, Niceness, Which};
use sake_linux_core::userns::Global;
use sake_num::{Absent, OrAbsent as _};
use crate::calls::SchedulerCall;
use crate::disk::Disk;
use sake_linux_core::sched_attr::{self, Attributes, Declined, Reading, SIZE_FIELD};
use sake_linux_core::sched_policy::{self, Query, Users, Wanted};
use kome::ProcessId;
use sake_mem::guest::len64;

use super::options::Memories;
use super::{Processes, failure};
use crate::abi::Abi;
use crate::end::{Case, End, Unsupported, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::run::table::Task;

/// `sched_setattr` の引数と呼んだ番号。
#[derive(Clone, Copy)]
pub(super) struct Setting {
    pub(super) process: u32,
    pub(super) at: u64,
    pub(super) flags: u32,
    pub(super) call: u32,
}

/// 順番の決め方と優先度の呼び出しの引数と呼んだ番号。
#[derive(Clone, Copy)]
pub(super) struct Asked {
    pub(super) query: Query,
    pub(super) first: u32,
    pub(super) second: u64,
    pub(super) third: u64,
    pub(super) call: u32,
}

/// `at` から `bytes` の長さを全て読めたか。
fn fill<R: sake_guestmem::region::Region>(memories: &mut Memories<'_, R>, process: ProcessId, abi: Abi, at: u64, bytes: &mut [u8]) -> Result<bool, End> {
    let mut memory = memories.of(process)?;
    Ok(abi.reaches(at, len64(bytes.len())) && memory.copy_in(at, bytes)? == bytes.len())
}

/// `bytes` を `at` に全て書けたか。
fn store<R: sake_guestmem::region::Region>(memories: &mut Memories<'_, R>, process: ProcessId, abi: Abi, at: u64, bytes: &[u8]) -> Result<bool, End> {
    let mut memory = memories.of(process)?;
    Ok(abi.reaches(at, len64(bytes.len())) && memory.copy_out(at, bytes)? == bytes.len())
}

impl<M: Machine> Processes<M> {
    /// `task` の呼んだ sched_getattr の答え。
    ///
    /// # 契約
    /// - 拒む: 引数の誤りは EINVAL、居ないスレッドは ESRCH、書けない番地は EFAULT
    /// - 後: 指すスレッドの `struct sched_attr` を書いて 0 @test(processes_behave_like_linux)
    pub(super) fn scheduling_attributes(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, wanted: Reading) -> Result<u64, End> {
        let length = match sched_attr::reading(wanted) {
            Ok(length) => length,
            Err(errno) => return Ok(failure(errno)),
        };
        let thread = if wanted.process == 0 { task.thread } else { wanted.process };
        let Some(holder) = self.holders(task).into_iter().find(|holder| holder.process == thread) else { return Ok(failure(Errno::NoProcess)) };
        let bytes = sched_attr::reported(holder.niceness, length);
        let bytes = bytes.get(..length).ok_or(state("sched_attr の長さ"))?;
        Ok(if store(memories, task.placed.process, M::ABI, wanted.at, bytes)? { 0 } else { failure(Errno::BadAddress) })
    }

    /// `task` の呼んだ sched_setattr の答え。
    ///
    /// # 契約
    /// - 拒む: `SCHED_NORMAL` の他の順番の決め方と旗は扱わない使い方。他の誤りは Linux と同じ errno で、大きさの誤りは先頭に 56 を書く
    /// - 後: 指すスレッドの nice 値を付けて 0 @test(processes_behave_like_linux) @test(sake-linux::run stops::another_scheduling_policy_stops_with_its_name)
    /// - 失敗: 変えうる self, task — 大きさの欄を書いた後で断る
    pub(super) fn set_attributes(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, Setting { process, at, flags, call }: Setting) -> Result<u64, End> {
        if at == 0 || process.cast_signed() < 0 || flags != 0 {
            return Ok(failure(Errno::Invalid));
        }
        let mut size = [0; 4];
        if !fill(memories, task.placed.process, M::ABI, at, &mut size)? {
            return Ok(failure(Errno::BadAddress));
        }
        let parsed = match sched_attr::declared(u32::from_le_bytes(size)) {
            Ok(length) => {
                let mut bytes = vec![0; length];
                if !fill(memories, task.placed.process, M::ABI, at, &mut bytes)? {
                    return Ok(failure(Errno::BadAddress));
                }
                Attributes::parsed(&bytes)
            }
            Err(errno) => Err(errno),
        };
        let attributes = match parsed {
            Ok(attributes) => attributes,
            Err(Errno::ArgumentsTooLong) => {
                let written = store(memories, task.placed.process, M::ABI, at, &SIZE_FIELD)?;
                return Ok(failure(if written { Errno::ArgumentsTooLong } else { Errno::BadAddress }));
            }
            Err(errno) => return Ok(failure(errno)),
        };
        let thread = if process == 0 { task.thread } else { process };
        let caller = task.process.holder(task.thread, &task.own);
        let Some(holder) = self.holders(task).into_iter().find(|holder| holder.process == thread) else { return Ok(failure(Errno::NoProcess)) };
        match attributes.niceness(caller.user, &holder) {
            Ok(niceness) => {
                if let Some((held, _)) = self.standing(task, thread) {
                    *held = niceness;
                }
                Ok(0)
            }
            Err(Declined::Error(errno)) => Ok(failure(errno)),
            Err(Declined::Unhandled) => Err(End::Unsupported(Unsupported::Use { call, case: Case::Scheduling })),
        }
    }

    /// `task` の呼んだ sched_getscheduler・sched_getparam・sched_setscheduler・sched_setparam・sched_get_priority_max・min の答え。
    ///
    /// # 契約
    /// - 拒む: 引数の誤りは EINVAL、居ないスレッドは ESRCH、読み書きできない番地は EFAULT。`SCHED_NORMAL` の他への切り替えは扱わない使い方
    /// - 後: どのスレッドの決め方も `SCHED_NORMAL` で、優先度は 0 @test(processes_behave_like_linux)
    pub(super) fn scheduling_policy(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, Asked { query, first, second, third, call }: Asked) -> Result<u64, End> {
        // (`sched_setscheduler` の二つ目は決め方で、構造体は三つ目。他は二つ目が構造体)
        let (chosen, at) = match query {
            Query::SetScheduler => (u32::try_from(second & u64::from(u32::MAX)).map_err(|_| state("順番の決め方の値"))?, third),
            Query::Highest | Query::Lowest => {
                return Ok(match sched_policy::priorities(first) {
                    Ok((lowest, highest)) => u64::from(if query == Query::Highest { highest } else { lowest }),
                    Err(errno) => failure(errno),
                });
            }
            Query::SetParameter | Query::Parameter | Query::Scheduler => (0, second),
        };
        let structured = query != Query::Scheduler;
        if first.cast_signed() < 0 || chosen.cast_signed() < 0 || (structured && at == 0) {
            return Ok(failure(Errno::Invalid));
        }
        let mut priority = [0; 4];
        if (query == Query::SetParameter || query == Query::SetScheduler) && !fill(memories, task.placed.process, M::ABI, at, &mut priority)? {
            return Ok(failure(Errno::BadAddress));
        }
        let thread = if first == 0 { task.thread } else { first };
        let Some(holder) = self.holders(task).into_iter().find(|holder| holder.process == thread) else { return Ok(failure(Errno::NoProcess)) };
        let users = Users { caller: task.process.holder(task.thread, &task.own).user, target: holder.user };
        let priority = u32::from_le_bytes(priority);
        Ok(match query {
            Query::Parameter => {
                if store(memories, task.placed.process, M::ABI, at, &0_u32.to_le_bytes())? { 0 } else { failure(Errno::BadAddress) }
            }
            Query::SetParameter => match sched_policy::parameter(priority, users) {
                Ok(()) => 0,
                Err(errno) => failure(errno),
            },
            Query::SetScheduler => match sched_policy::scheduler(Wanted { policy: chosen, priority }, users) {
                Ok(()) => 0,
                Err(Declined::Error(errno)) => failure(errno),
                Err(Declined::Unhandled) => return Err(End::Unsupported(Unsupported::Use { call, case: Case::Scheduling })),
            },
            // (`SCHED_NORMAL` の番号)
            Query::Scheduler | Query::Highest | Query::Lowest => 0,
        })
    }
}

impl<M: Machine> Processes<M> {
    /// `task` の順番と CPU の呼び出しを行い、戻す答えを返す。
    ///
    /// # 契約
    /// - 後: 実行の外のプロセス (番号 1 と始めの親) も指せる @test(processes_behave_like_linux)
    /// - 後: nice 値は写したプロセスと実行し直したプロセスに引き継ぎ、大きいほど順番が短い @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self, task — 結果を一部書いた後で断る
    pub(super) fn scheduler<S: Store>(&mut self, memories: &mut Memories<'_, M::Region>, task: &mut Task<M::Cpu>, disk: &Disk<S>, (wanted, call): (SchedulerCall, u32)) -> Result<u64, End> {
        let caller = task.process.holder(task.thread, &task.own);
        Ok(match wanted {
            SchedulerCall::Priority { which, who } => match Which::numbered(priority::Named { which, who: named_user(disk, task.process.number(), which == PRIO_USER, who) }, &caller) {
                Ok(which) => match priority::strongest(&self.holders(task), which) {
                    Ok(value) => value,
                    Err(errno) => failure(errno),
                },
                Err(errno) => failure(errno),
            },
            SchedulerCall::SetPriority { which, who, value } => match Which::numbered(priority::Named { which, who: named_user(disk, task.process.number(), which == PRIO_USER, who) }, &caller) {
                Ok(which) => {
                    let niceness = Niceness::clamped(value);
                    let (changed, answer) = priority::change(&self.holders(task), caller.user, which, niceness);
                    for thread in changed {
                        if let Some((held, _)) = self.standing(task, thread) {
                            *held = niceness;
                        }
                    }
                    match answer {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    }
                }
                Err(errno) => failure(errno),
            },
            SchedulerCall::IoPriority { which, who } => match ioprio::whom(priority::Named { which, who: named_user(disk, task.process.number(), which == IOPRIO_WHO_USER, who) }, &caller).and_then(|which| ioprio::reported(&self.holders(task), which)) {
                Ok(value) => value.into(),
                Err(errno) => failure(errno),
            },
            // (値を確かめてから、相手を探す)
            SchedulerCall::SetIoPriority { which, who, value } => match IoPriority::parsed(value, caller.user == 0).and_then(|wanted| Ok((wanted, ioprio::whom(priority::Named { which, who: named_user(disk, task.process.number(), which == IOPRIO_WHO_USER, who) }, &caller)?))) {
                Ok((wanted, which)) => {
                    let (changed, answer) = ioprio::assigned(&self.holders(task), caller.user, which);
                    for thread in changed {
                        if let Some((_, held)) = self.standing(task, thread) {
                            *held = wanted;
                        }
                    }
                    match answer {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    }
                }
                Err(errno) => failure(errno),
            },
            SchedulerCall::Policy { query, first, second, third } => self.scheduling_policy(memories, task, Asked { query, first, second, third, call })?,
            SchedulerCall::Attributes(wanted) => self.scheduling_attributes(memories, task, wanted)?,
            SchedulerCall::SetAttributes { process, at, flags } => self.set_attributes(memories, task, Setting { process, at, flags, call })?,
            // (持ち分を使い切ったことにして、待っている相手に順番を譲る)
            SchedulerCall::Yield => {
                self.used = u64::MAX;
                0
            }
            SchedulerCall::Affinity { process, length, at } => {
                let wide = match M::ABI {
                    Abi::I386 => false,
                    Abi::Arm64 | Abi::X64 => true,
                };
                match affinity::told(length, wide) {
                    Ok(mask) => {
                        if process != 0 && self.holders(task).iter().all(|holder| holder.process != process) {
                            failure(Errno::NoProcess)
                        } else {
                            let mut memory = memories.of(task.placed.process)?;
                            if M::ABI.reaches(at, len64(mask.len())) && memory.copy_out(at, mask)? == mask.len() { len64(mask.len()) } else { failure(Errno::BadAddress) }
                        }
                    }
                    Err(errno) => failure(errno),
                }
            }
            SchedulerCall::SetAffinity { process, length, at } => {
                // (CPU の集まりは 8 バイトまでを読む)
                let mut mask = [0; 8];
                let length = match usize::try_from(length) {
                    Ok(length) => length.min(mask.len()),
                    // (番地の幅に収まらない長さは、CPU の集まりより長い)
                    Err(std::num::TryFromIntError { .. }) => mask.len(),
                };
                let read = mask.get_mut(..length).ok_or(state("CPU の集まりの長さ"))?;
                let mut memory = memories.of(task.placed.process)?;
                if !M::ABI.reaches(at, len64(length)) || memory.copy_in(at, read)? != length {
                    return Ok(failure(Errno::BadAddress));
                }
                let holders = self.holders(task);
                let target = holders.iter().find(|holder| holder.process == if process == 0 { caller.process } else { process });
                match target {
                    None => failure(Errno::NoProcess),
                    Some(holder) if caller.user != 0 && caller.user != holder.user => failure(Errno::NotPermitted),
                    Some(_) => match affinity::accepted(&mask) {
                        Ok(()) => 0,
                        Err(errno) => failure(errno),
                    },
                }
            }
        })
    }
}

/// `PRIO_USER`。
const PRIO_USER: u32 = 2;
/// `IOPRIO_WHO_USER`。
const IOPRIO_WHO_USER: u32 = 3;

/// `setpriority` などの相手の番号。利用者を指すなら、呼んだプロセス `process` の名前空間の番号を始めの番号にする
/// (対応の無い番号は、どの利用者も指さない)。
fn named_user<S: Store>(disk: &Disk<S>, process: u32, user: bool, who: u32) -> u32 {
    if !user || who == 0 {
        return who;
    }
    disk.users.view(process).users.global(who).map(Global::number).absent(Absent::NotFound, u32::MAX)
}
