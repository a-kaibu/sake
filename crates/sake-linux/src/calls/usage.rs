//! 使った資源を答えるシステムコール。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;

use crate::calls::Service;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::usage::{TICK_NANOS, Usage};

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 内容を置いているバイト数を、最大に数える (メモリを減らす呼び出しの前と、量を答える前)。
    pub(super) fn observe(&mut self) -> Result<(), Failure> {
        let resident = self.memory.resident()?;
        let own = &mut self.process.account.own;
        own.peak = own.peak.max(resident);
        Ok(())
    }

    /// getrusage(2)。`who` は 0 が自分、-1 が受け取った子、1 がこのスレッド。
    ///
    /// # 契約
    /// - 拒む: 他の `who` なら EINVAL、書けない番地なら EFAULT
    /// - 後: `at` に rusage があり、答えは 0 @test(usage_is_counted_like_linux)
    pub(super) fn usage(&mut self, who: u32, at: u64) -> Result<u64, Failure> {
        self.observe()?;
        let usage = match who.cast_signed() {
            0 => self.process.account.own,
            // (メモリの最大は、スレッドでもプロセスのもの)
            1 => Usage { peak: self.process.account.own.peak, ..self.thread.used },
            -1 => self.process.account.children,
            _ => return Err(Errno::Invalid.into()),
        };
        let bytes = usage.rusage(self.abi);
        if self.memory.copy_out(at, &bytes)? < bytes.len() { Err(Errno::BadAddress.into()) } else { Ok(0) }
    }

    /// times(2)。答えは起動からの clock_t の刻みの数。
    ///
    /// # 契約
    /// - 拒む: 書けない番地なら EFAULT
    /// - 後: `at` が 0 でなければ、自分と受け取った子の時間の tms がある @test(usage_is_counted_like_linux)
    pub(super) fn times(&mut self, at: u64) -> Result<u64, Failure> {
        if at != 0 {
            let account = self.process.account;
            let bytes = self.abi.encode(&[account.own.ticks(), 0, account.children.ticks(), 0]);
            if self.memory.copy_out(at, &bytes)? < bytes.len() {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(self.host.now().nanos() / TICK_NANOS)
    }
}
