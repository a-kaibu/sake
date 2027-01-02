//! プログラムと今のスレッドのことを聞く関数 (`sysconf`、`getentropy`、`pthread_self` など)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::sysconf;
use sake_mac_core::threads::Id;
use sake_process::input::Input;

use super::super::{Service, Stop};
use crate::end::{Case, End};

/// `getentropy` が一度に渡す長さの上限。
const ENTROPY: u64 = 256;
/// 最初のスレッドのスタックの大きさ (8 MiB)。
const MAIN_STACK: u64 = 8 << 20;
/// `EFAULT`・`ENAMETOOLONG`・`EINVAL`。
const BAD_ADDRESS: u8 = 14;
const NAME_TOO_LONG: u8 = 63;
/// `int` の -1。
const FAILED_INT: u64 = 0xFFFF_FFFF;
const INVALID: u8 = 22;
/// スレッドの名前の長さの上限 (終わりの 0 を除く)。
const NAME: usize = 63;
/// C の `int` と `long` の -1。
const FAILED: u64 = u64::MAX;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `sysconf(name)`。
    pub(super) fn configured(&mut self, name: u64) -> Result<u64, Stop> {
        let [a, b, c, d, ..] = name.to_le_bytes();
        match sysconf::answer(i32::from_le_bytes([a, b, c, d])) {
            sysconf::Answer::Value(value) => Ok(value),
            sysconf::Answer::Unlimited => Ok(FAILED),
            sysconf::Answer::OpenFiles => Ok(self.files.descriptor_limit().into()),
            sysconf::Answer::Unknown => self.set_errno(INVALID).map(|()| FAILED),
            sysconf::Answer::Unmeasured => Err(Stop::Unmeasured(Case::Command)),
        }
    }

    /// `getentropy(buffer, length)`。
    pub(super) fn entropy(&mut self, at: u64, len: u64) -> Result<u64, Stop> {
        if len > ENTROPY {
            return self.set_errno(INVALID).map(|()| FAILED);
        }
        let mut bytes = [0; 256];
        let piece = usize::try_from(len).map_err(|_| Stop::Unmeasured(Case::Address))?;
        let piece = bytes.get_mut(..piece).ok_or(Stop::Unmeasured(Case::Address))?;
        self.input.random(piece).map_err(|error| Stop::End(End::Host(error)))?;
        if self.memory.copy_out(self.files, at, piece)? < piece.len() {
            return self.set_errno(BAD_ADDRESS).map(|()| FAILED);
        }
        Ok(0)
    }

    /// `SecRandomCopyBytes(random, count, bytes)`。`random` は既定の乱数 (0) だけを測った。
    pub(super) fn secure_random(&mut self, random: u64, count: u64, at: u64) -> Result<u64, Stop> {
        if random != 0 {
            return Err(Stop::Unmeasured(Case::Flags));
        }
        let mut bytes = [0; 256];
        let mut done = 0_u64;
        while done < count {
            let piece = match usize::try_from(count.saturating_sub(done)) {
                Ok(rest) if rest < bytes.len() => rest,
                Ok(_) | Err(_) => bytes.len(),
            };
            let Some(piece) = bytes.get_mut(..piece) else { return Err(Stop::Unmeasured(Case::Address)) };
            self.input.random(piece).map_err(|error| Stop::End(End::Host(error)))?;
            if self.memory.copy_out(self.files, at.wrapping_add(done), piece)? < piece.len() {
                return Err(Stop::Unmeasured(Case::Address));
            }
            done = done.saturating_add(sake_mem::guest::len64(piece.len()));
        }
        Ok(0)
    }

    /// 今のスレッドの `pthread_t`。
    pub(super) const fn current_thread(&self) -> u64 {
        self.libc.local.id.0
    }

    /// `pthread_get_stackaddr_np(thread)`: スタックの上端。
    pub(super) fn stack_top(&self, thread: u64) -> Result<u64, Stop> {
        self.stack_bytes(thread).map(|_| thread)
    }

    /// `pthread_get_stacksize_np(thread)`。
    pub(super) fn stack_bytes(&self, thread: u64) -> Result<u64, Stop> {
        if Id(thread) == Id::default() {
            Ok(MAIN_STACK)
        } else {
            self.libc.threads.size_of(Id(thread)).ok_or(Stop::Unmeasured(Case::Address))
        }
    }

    /// `pthread_setname_np(name)`: 名前を読む関数はまだ無いので、長さを確かめるだけ。
    pub(super) fn name_thread(&mut self, at: u64) -> Result<u64, Stop> {
        let name = self.string(at, NAME.saturating_add(1))?;
        if name.len() <= NAME {
            return Ok(0);
        }
        self.set_errno(NAME_TOO_LONG).map(|()| FAILED_INT)
    }
}
