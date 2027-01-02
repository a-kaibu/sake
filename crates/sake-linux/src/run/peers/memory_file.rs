//! `/proc/<番号>/mem` の読み書き。相手の空間には `ptrace` と同じく権限の無いページにも届く (`FOLL_FORCE`)。

use sake_files::store::Store;
use sake_linux_core::uring::Direction;
use sake_mem::guest::len64;
use sake_num::{Absent, OrAbsent as _};
use sake_process::space::PAGE_BYTES;

use crate::calls::RemoteAccess;
use crate::disk::Disk;
use crate::end::{End, state};
use crate::errno::Errno;
use crate::machine::Machine;
use crate::run::options::Memories;
use crate::run::table::Task;
use crate::run::{Processes, broken, failure};

/// 一度に写す長さ。
const PIECE: u64 = PAGE_BYTES;

/// 一つの範囲を読み書きした結果 (`mem_rw`)。失敗しても、写せた分だけ位置は進む。
struct Moved {
    done: u64,
    failed: Option<Errno>,
}

impl<M: Machine> Processes<M> {
    /// `access` の範囲を読み書きし、戻す答えを返す。
    ///
    /// # 契約
    /// - 拒む: 呼んだ側の範囲に触れられなければ EFAULT、空間に一つも届かなければ EIO
    /// - 後: 読み書きできた長さ。途中で届かなければその前まで。`execve` したか終わった相手なら 0。位置を指さなければ今の位置が進む @test(proc_memory_behaves_like_linux)
    pub(in crate::run) fn access_memory<S: Store>(&self, memories: &mut Memories<'_, M::Region>, task: &Task<M::Cpu>, disk: &mut Disk<S>, access: &RemoteAccess) -> Result<u64, End> {
        let space = disk.files.address_space(access.fd).ok_or_else(|| state("mem でない記述子の読み書き"))?;
        let thread = self.process_behind(task, space.process.0);
        let target = if thread == task.process.number() || thread == task.thread {
            Some(task.placed.process)
        } else {
            self.tasks.thread(thread).map(|(_, entry)| entry.strand.placed.process)
        };
        let Some(target) = target.filter(|_| space.current) else { return Ok(0) };
        let own = task.placed.process;
        let mut at = access.at.absent(Absent::Omitted, space.offset).cast_unsigned();
        let mut total = 0_u64;
        let mut failed = None;
        for &(start, length) in &access.pieces {
            let moved = copy(memories, (own, start), (target, at), length, access.direction)?;
            at = at.wrapping_add(moved.done);
            // (失敗した範囲の長さは、答えに数えない)
            if moved.failed.is_some() {
                failed = moved.failed;
                break;
            }
            total = total.saturating_add(moved.done);
            if moved.done < length {
                break;
            }
        }
        if access.at.is_none() {
            disk.files.told_passed(access.fd, at.wrapping_sub(space.offset.cast_unsigned())).map_err(broken)?;
        }
        Ok(match failed {
            Some(errno) if total == 0 => failure(errno),
            Some(_) | None => total,
        })
    }
}

/// 呼んだ空間 `own` の `start` と、相手の空間 `other` の `at` の間で、`length` バイトを一ページの長さずつ写す。
fn copy<R: sake_guestmem::region::Region>(
    memories: &mut Memories<'_, R>,
    (own, start): (kome::ProcessId, u64),
    (other, at): (kome::ProcessId, u64),
    length: u64,
    direction: Direction,
) -> Result<Moved, End> {
    let mut done = 0_u64;
    while done < length {
        let (here, there) = (start.wrapping_add(done), at.wrapping_add(done));
        let wanted = length.saturating_sub(done).min(PIECE);
        let mut bytes = vec![0; usize::try_from(wanted).map_err(|_| state("写す長さ"))?];
        let moved = match direction {
            Direction::Read => {
                let got = memories.of(other)?.reach_read(there, &mut bytes)?;
                let Some(read) = bytes.get(..got) else { return Err(state("読んだ長さ")) };
                if memories.of(own)?.copy_out(here, read)? < got {
                    return Ok(Moved { done, failed: Some(Errno::BadAddress) });
                }
                len64(got)
            }
            Direction::Write => {
                if memories.of(own)?.copy_in(here, &mut bytes)? < bytes.len() {
                    return Ok(Moved { done, failed: Some(Errno::BadAddress) });
                }
                len64(memories.of(other)?.reach_write(there, &bytes)?)
            }
        };
        if moved == 0 {
            return Ok(Moved { done, failed: (done == 0).then_some(Errno::Io) });
        }
        done = done.saturating_add(moved);
    }
    Ok(Moved { done, failed: None })
}
