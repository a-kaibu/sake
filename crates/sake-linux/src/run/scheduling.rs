//! `sched_getattr`・`sched_setattr` のゲストのメモリとの受け渡し。判断は [`sched_attr`]。

use sake_linux_core::sched_attr::{self, Attributes, Declined, Reading, SIZE_FIELD};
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
    /// - 後: 指すスレッドの nice 値を付けて 0 @test(processes_behave_like_linux) @test(sake-linux::run scheduling::another_scheduling_policy_stops_with_its_name)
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
}
