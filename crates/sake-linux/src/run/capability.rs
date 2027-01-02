//! `capget` の相手のスレッドの権限を調べて書く。

use sake_files::store::Store;
use sake_linux_core::capability::{self, Bearer, Version};
use sake_mem::guest::len64;

use super::options::Memories;
use super::{Processes, failure};
use crate::disk::Disk;
use crate::end::End;
use crate::errno::Errno;
use crate::machine::Machine;
use crate::run::table::Task;

/// `capget` の相手と書き先。
#[derive(Clone, Copy)]
pub(super) struct Asking {
    pub(super) thread: u32,
    pub(super) version: Version,
    pub(super) data: u64,
}

impl<M: Machine> Processes<M> {
    /// `task` の呼んだ capget の答え。
    ///
    /// # 契約
    /// - 拒む: 居ないスレッドは ESRCH、書けない番地は EFAULT
    /// - 後: 相手の権限を書いて 0 @test(runtime_calls_match_linux)
    pub(super) fn capabilities<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &Disk<S>, Asking { thread, version, data }: Asking) -> Result<u64, End> {
        let Some(holder) = self.holders(task).into_iter().find(|holder| holder.process == thread) else { return Ok(failure(Errno::NoProcess)) };
        let held = capability::holding(Bearer { capable: disk.users.capable(thread), user: holder.user, named: disk.users.number(thread).is_some() });
        let bytes = capability::reported(held.sets(), version);
        let mut memory = memories.of(task.placed.process)?;
        let written = M::ABI.reaches(data, len64(bytes.len())) && memory.copy_out(data, &bytes)? == bytes.len();
        Ok(if written { 0 } else { failure(Errno::BadAddress) })
    }
}
