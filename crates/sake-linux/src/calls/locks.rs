//! ファイルの鍵 (`flock`)。

use sake_core::host::{Clock, Console, Control};
use sake_files::Lock;
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::Service;
use crate::calls::files::failure;
use crate::end::Case;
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
        if self.disk.files.flock(fd, wanted).map_err(failure)? {
            Ok(0)
        } else if operation & AT_ONCE != 0 {
            Err(Errno::Again.into())
        } else {
            Err(Failure::Waits(Waits { case: Case::EndlessLock, done: 0, until: None, input: false, opened: None, queued: 0 }))
        }
    }
}
