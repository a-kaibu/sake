//! ファイルの鍵 (`flock` と fcntl の範囲の鍵)。

use sake_core::host::{Clock, Console, Control};
use sake_files::{Extent, Lock, RecordOwner, Shown, Taken, Wanted};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::locks::{self, Bases, END, Flock, Layout};

use crate::abi::Abi;
use crate::calls::Service;
use crate::calls::files::failure;
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::{Failure, Waits};

/// `LOCK_SH`。
const SHARED: u32 = 1;
/// `LOCK_EX`。
const EXCLUSIVE: u32 = 2;
/// `LOCK_NB`。
const AT_ONCE: u32 = 4;
/// `LOCK_UN`。
const UNLOCK: u32 = 8;
/// `LOCK_MAND` (取り除かれた指定)。
const MANDATORY: u32 = 32;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// flock(2)。
    ///
    /// # 契約
    /// - 拒む: 指定が `LOCK_SH`・`LOCK_EX`・`LOCK_UN` の一つでなければ EINVAL、開いていない記述子は EBADF、`LOCK_NB` で他の持ち主とぶつかれば EAGAIN
    /// - 後: `LOCK_MAND` を含む指定は何もせず 0。ぶつかれば鍵が空くまで待つ @test(sake-linux::native processes_behave_like_linux)
    pub(super) fn file_lock(&mut self, fd: i32, operation: u32) -> Result<u64, Failure> {
        if operation & MANDATORY != 0 {
            return Ok(0);
        }
        let wanted = match operation & !AT_ONCE {
            SHARED => Some(Lock::Shared),
            EXCLUSIVE => Some(Lock::Exclusive),
            UNLOCK => None,
            _ => return Err(Errno::Invalid.into()),
        };
        if self.disk.files.flock(fd, wanted, operation & AT_ONCE == 0).map_err(failure)? {
            Ok(0)
        } else if operation & AT_ONCE != 0 {
            Err(Errno::Again.into())
        } else {
            Err(Failure::Waits(Waits { case: Case::EndlessLock, done: 0, until: None, input: false, opened: None, queued: 0, reading: None }))
        }
    }

    /// fcntl(2) の範囲の鍵の命令 (`F_GETLK`・`F_SETLK`・`F_SETLKW` と、その 64 ビットと OFD の形)。
    ///
    /// # 契約
    /// - 拒む: 読めない番地は EFAULT、知らない種類や範囲は EINVAL か EOVERFLOW、向きの合わない記述子は EBADF、OFD の `l_pid` が 0 でなければ EINVAL、ぶつかれば EAGAIN、待てば行き詰まれば EDEADLK
    /// - 後: `F_SETLKW` はぶつかる鍵が空くまで待つ @test(sake-linux::native processes_behave_like_linux)
    pub(super) fn record_lock(&mut self, fd: i32, command: RecordCommand, at: u64) -> Result<u64, Failure> {
        let RecordCommand { asks, waits, by, layout } = command;
        let access = self.disk.files.opened(fd).map_err(failure)?.access;
        let mut bytes = self.read_all(at, layout.size())?;
        let mut record = layout.read(&bytes);
        let lock = match record.kind {
            locks::READ => Some(Lock::Shared),
            locks::WRITE => Some(Lock::Exclusive),
            // (自分の鍵を聞けるのは、開いたものの鍵だけ)
            locks::UNLOCK if !asks || by == RecordOwner::Open => None,
            _ => return Err(Errno::Invalid.into()),
        };
        let extent = self.record_extent(fd, record)?;
        if !asks && ((lock == Some(Lock::Shared) && !access.reads()) || (lock == Some(Lock::Exclusive) && !access.writes())) {
            return Err(Errno::BadDescriptor.into());
        }
        if by == RecordOwner::Open && record.pid != 0 {
            return Err(Errno::Invalid.into());
        }
        let wanted = Wanted { by, extent, lock };
        if asks {
            match self.disk.files.record_found(fd, wanted).map_err(failure)? {
                Some(found) => {
                    record.kind = if found.lock == Lock::Shared { locks::READ } else { locks::WRITE };
                    record.whence = 0;
                    record.start = i64::try_from(found.extent.first).map_err(|_| state("鍵の始め"))?;
                    record.length = if found.extent.last == END { 0 } else { i64::try_from(found.extent.last.saturating_sub(found.extent.first).saturating_add(1)).map_err(|_| state("鍵の長さ"))? };
                    record.pid = match found.pid {
                        Some(pid) => i32::try_from(self.pids().shown(pid).number()).map_err(|_| state("プロセスの番号"))?,
                        None => -1,
                    };
                }
                None => record.kind = locks::UNLOCK,
            }
            layout.write(record, &mut bytes)?;
            self.write_all(at, &bytes)?;
            return Ok(0);
        }
        match self.disk.files.record_set(fd, wanted, waits).map_err(failure)? {
            Taken::Done => Ok(0),
            Taken::Busy if waits => Err(Failure::Waits(Waits { case: Case::EndlessLock, done: 0, until: None, input: false, opened: None, queued: 0, reading: None })),
            Taken::Busy => Err(Errno::Again.into()),
            Taken::Deadlock => Err(Errno::Deadlock.into()),
        }
    }

    fn record_extent(&self, fd: i32, record: Flock) -> Result<Extent, Failure> {
        let position = self.disk.files.position(fd).map_err(failure)?;
        let size = match self.disk.files.stat_open(fd).map_err(failure)? {
            Shown::Node(stat) => i64::try_from(stat.size).map_err(|_| state("ファイルの大きさ"))?,
            Shown::Pipe { .. } | Shown::Outside(_) | Shown::Socket { .. } | Shown::Anonymous | Shown::Ring { .. } => 0,
        };
        let (first, last) = locks::range(record, Bases { position, size })?;
        Ok(Extent { first, last })
    }
}

/// fcntl の範囲の鍵の命令の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecordCommand {
    /// 鍵を聞くだけ (`F_GETLK`)。
    asks: bool,
    /// 空くまで待つ (`F_SETLKW`)。
    waits: bool,
    by: RecordOwner,
    layout: Layout,
}

/// `abi` の fcntl の命令 `command` が範囲の鍵の命令なら、その中身。
pub(super) const fn record_command(abi: Abi, command: u32) -> Option<RecordCommand> {
    let (first, by, layout) = match (abi, command) {
        (Abi::I386, 5..=7) => (5, RecordOwner::Process, Layout::Narrow),
        (Abi::I386, 12..=14) => (12, RecordOwner::Process, Layout::Packed),
        (Abi::I386, 36..=38) => (36, RecordOwner::Open, Layout::Packed),
        (Abi::Arm64 | Abi::X64, 5..=7) => (5, RecordOwner::Process, Layout::Wide),
        (Abi::Arm64 | Abi::X64, 36..=38) => (36, RecordOwner::Open, Layout::Wide),
        _ => return None,
    };
    let kind = command.saturating_sub(first);
    Some(RecordCommand { asks: kind == 0, waits: kind == 2, by, layout })
}
