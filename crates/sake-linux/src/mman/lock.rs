//! `mlock`・`mlock2`・`munlock`・`munlockall`: 区画に固定の印を付ける。内容は追い出さないので、印は上限の勘定と、
//! 固定した所を捨てる呼び出しを断ることに使う。

use sake_guestmem::region::Region;
use sake_linux_core::memory_lock::{Allowance, Pages, Populate};
use sake_process::space::PAGE_BYTES;

use super::{Failure, ProcessMemory};
use crate::errno::Errno;

impl<R: Region> ProcessMemory<'_, R> {
    /// mlock(2) と mlock2(2)。`pages` を固定する。
    ///
    /// # 契約
    /// - 拒む: 頼めなければ EPERM、上限を越えるか、使っていない所か触れられない所があれば ENOMEM、番地の終わりを越えれば EINVAL
    /// - 後: 範囲に固定の印を付ける。`Populate::Now` なら全てのページに内容を置く @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self — 使っていない所の手前までは固定してから断る
    pub(crate) fn lock_memory(&mut self, pages: Pages, populate: Populate, allowance: Allowance) -> Result<u64, Failure> {
        allowance.may_lock()?;
        let everything = self.locked_bytes();
        // (固定し直す分は数えない)
        let held = match pages.range() {
            Ok(range) => self.layout.areas.locked_within(&range),
            // (番地の終わりを越える範囲は、上限を調べた後で断る)
            Err(Errno::Invalid) => 0,
            Err(other) => return Err(other.into()),
        };
        if !allowance.holds(everything.saturating_add(pages.length()).saturating_sub(held)) {
            return Err(Errno::NoMemory.into());
        }
        let range = pages.range()?;
        if range.is_empty() {
            return Ok(0);
        }
        if self.layout.areas.lock(&range, true) < range.end {
            return Err(Errno::NoMemory.into());
        }
        if populate == Populate::Now {
            let mut page = range.start;
            while page < range.end {
                if self.copy_in(page, &mut [0])? < usize::from(true) {
                    return Err(Errno::NoMemory.into());
                }
                page = page.saturating_add(PAGE_BYTES);
            }
        }
        Ok(0)
    }

    /// munlock(2)。`pages` の固定を解く。
    ///
    /// # 契約
    /// - 拒む: 番地の終わりを越えれば EINVAL、使っていない所があれば ENOMEM
    /// - 後: 範囲に固定の印が無い @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.layout — 使っていない所の手前までは解いてから断る
    pub(crate) fn unlock_memory(&mut self, pages: Pages) -> Result<u64, Failure> {
        let range = pages.range()?;
        if range.is_empty() || self.layout.areas.lock(&range, false) >= range.end { Ok(0) } else { Err(Errno::NoMemory.into()) }
    }

    /// munlockall(2)。
    pub(crate) fn unlock_all_memory(&mut self) {
        self.layout.areas.unlock_all();
    }

    /// 固定しているバイト数。
    pub(crate) fn locked_bytes(&self) -> u64 {
        self.layout.areas.locked_within(&(0..u64::MAX))
    }
}
