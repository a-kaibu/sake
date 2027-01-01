//! システムの情報を尋ねる呼び出し (`sysctl`)。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::kinfo::{self, Described, Dispositions, Holder};
use sake_process::input::Input;

use super::{Answer, DONE, PARENT, Service, Stop};
use crate::end::Case;

/// `{CTL_KERN, KERN_PROC, KERN_PROC_PID}`。
const ONE_PROCESS: [u32; 3] = [1, 14, 1];

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `sysctl(name, namelen, oldp, oldlenp, newp, ...)`: 一つのプロセスの情報だけを尋ねられる。
    ///
    /// # 契約
    /// - 拒む: 他の名前と書き込みは `Unmeasured`、小さい入れ物は ENOMEM
    /// - 後: macOS と同じ答えと長さ @test(sake-mac::dynamic every_dynamic_file_ends_as_on_macos)
    pub(super) fn sysctl(&mut self, (name, count): (u64, u64), (old, length): (u64, u64), new: u64) -> Answer {
        if new != 0 || count != 4 {
            return Err(Stop::Unmeasured(Case::Command));
        }
        let asked = self.take(name, 16)?;
        let mut words = asked.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word));
        if words.by_ref().take(3).ne(ONE_PROCESS) {
            return Err(Stop::Unmeasured(Case::Command));
        }
        let wanted = words.next();
        let own = self.files.process().0;
        // (親は居るが、その情報は確かめていない)
        if wanted == Some(PARENT) {
            return Err(Stop::Unmeasured(Case::Command));
        }
        if old == 0 {
            let asked = if wanted == Some(own) { kinfo::ASKED } else { kinfo::ASKED_ABSENT };
            self.give(length, &asked.to_le_bytes())?;
            return Ok(DONE);
        }
        if wanted != Some(own) {
            self.give(length, &0u64.to_le_bytes())?;
            return Ok(DONE);
        }
        let room = self.take(length, 8)?;
        let room = room.first_chunk().map(|word| u64::from_le_bytes(*word));
        if room.is_none_or(|room| room < sake_mem::guest::len64(kinfo::SIZE)) {
            self.give(length, &0u64.to_le_bytes())?;
            return Err(Stop::Errno(kinfo::NO_MEMORY));
        }
        let started = super::stamp(self.host.wall());
        let identity = self.files.identity();
        let data = kinfo::described(&Described {
            started: kinfo::started(started.seconds, started.nanos, self.host.now().nanos()),
            process: own,
            parent: PARENT,
            identity: Holder { user: identity.user, group: identity.group },
            signals: Dispositions::of(&self.signals.actions),
            path: &self.libc.executable,
        });
        self.give(old, &data)?;
        self.give(length, &sake_mem::guest::len64(data.len()).to_le_bytes())?;
        Ok(DONE)
    }
}
