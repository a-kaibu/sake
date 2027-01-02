//! シグナルを記述子で読む (`signalfd`・`signalfd4` と、その read)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::signal::Signal;
use sake_linux_core::signals::descriptor::{RECORD_LEN, record};
use sake_mem::guest::len64;

use crate::calls::files::{failure, shown, status};
use crate::calls::transfer::asked;
use crate::calls::values::transfer;
use crate::calls::{Address, Piece, Service};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::run::ringing;

const CLOEXEC: u32 = 0x8_0000;
const NONBLOCK: u32 = 0x800;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// signalfd4(2)。`fd` が -1 なら開き、他はその口の読むシグナルを替える。
    ///
    /// # 契約
    /// - 拒む: `size` が 8 でないか知らない旗かシグナルの口でない記述子なら EINVAL、読めなければ EFAULT、開いていなければ EBADF
    /// - 後: SIGKILL と SIGSTOP の他の `set` を読む口の記述子 @test(signal_descriptors_match_linux)
    pub(in crate::calls) fn signal_file(&mut self, fd: i32, set: Address, size: Address, flags: u32) -> Result<u64, Failure> {
        if size != 8 {
            return Err(Errno::Invalid.into());
        }
        let Some(bytes) = self.given(set, 8)? else { return Err(Errno::BadAddress.into()) };
        if flags & !(CLOEXEC | NONBLOCK) != 0 {
            return Err(Errno::Invalid.into());
        }
        let bytes = bytes.first_chunk().copied().ok_or(Errno::BadAddress)?;
        let mask = u64::from_le_bytes(bytes) & !(Signal::KILL.bit() | Signal::STOP.bit());
        if fd == -1 {
            return self.disk.files.signals(mask, status(flags & NONBLOCK), flags & CLOEXEC != 0).map(shown).map_err(failure);
        }
        self.disk.files.set_signal_mask(fd, mask).map_err(failure)?;
        Ok(u64::from(fd.cast_unsigned()))
    }

    /// シグナルの口から読む。残っているものを、`signalfd_siginfo` が入る数まで取り出す。
    ///
    /// # 契約
    /// - 拒む: 128 バイトに足りなければ EINVAL、読むシグナルが無く待たない印があれば EAGAIN、始めの一つを写せなければ EFAULT (取り出したまま)
    /// - 後: 写したバイト数 @test(signal_descriptors_match_linux)
    /// - 失敗: 変えうる self — 取り出した後で写せなければ、そのシグナルは失われる (Linux)
    pub(in crate::calls) fn read_signals(&mut self, fd: i32, mask: u64, pieces: &[Piece]) -> Result<u64, Failure> {
        let record_len = len64(RECORD_LEN);
        let room = asked(pieces).checked_div(record_len).ok_or(Errno::Invalid)?;
        if room == 0 {
            return Err(Errno::Invalid.into());
        }
        let now = self.host.now().nanos();
        let users = self.disk.users.view(self.process.number()).users;
        let mut done = 0u64;
        let mut targets = pieces.iter().map(|&(start, len)| (start, transfer(len)));
        let mut target = targets.next();
        let mut taken = 0u64;
        while taken < room {
            let Some((signal, cause)) = self.signals.dequeue(&mut self.process.handlers, mask) else { break };
            // (古いタイマーのシグナルは捨てる)
            let Some(cause) = ringing::delivered(self.process, cause, now) else { continue };
            let bytes = record(signal.number(), cause, users);
            let mut left: &[u8] = &bytes;
            while !left.is_empty() {
                let Some((start, len)) = target else { break };
                let (part, after) = left.split_at(left.len().min(len));
                if self.memory.copy_out(start, part)? < part.len() {
                    return if done == 0 { Err(Errno::BadAddress.into()) } else { Ok(done) };
                }
                left = after;
                let rest = len.saturating_sub(part.len());
                target = if rest == 0 { targets.next() } else { Some((start.wrapping_add(len64(part.len())), rest)) };
            }
            taken = taken.saturating_add(1);
            done = done.saturating_add(record_len);
        }
        if done == 0 {
            return Err(self.blocked(fd, 0)?);
        }
        Ok(done)
    }
}
