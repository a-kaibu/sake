//! `getrusage`。量の数え方と並びは [`sake_mac_core::usage`] が持つ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_geom::Span;
use sake_guestmem::region::Region;
use sake_mac_core::usage::Usage;
use sake_process::input::Input;

use super::{Answer, BAD_ADDRESS, DONE, Service, Stop};

/// 自分の量を答える `who` (`RUSAGE_SELF`)。
const SELF: i32 = 0;
/// 受け取った子の量を答える `who` (`RUSAGE_CHILDREN`)。
const CHILDREN: i32 = -1;
/// EINVAL。
const INVALID: u8 = 22;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 置いてあるメモリを、最大に数える (メモリを減らす呼び出しの前と、量を答える前)。
    pub(super) fn observed(&mut self) -> Result<(), Stop> {
        let resident = self.memory.space.resident()?;
        let own = &mut self.libc.kin.account.own;
        own.peak = own.peak.max(resident);
        Ok(())
    }

    /// `munmap`。減る前のメモリを最大に数える。
    pub(super) fn unmapped(&mut self, span: Span<u64>) -> Answer {
        self.observed()?;
        Ok(self.memory.unmap(span).map(|()| DONE)?)
    }

    /// `getrusage(who, usage)`。
    pub(super) fn resources(&mut self, who: i32, at: u64) -> Answer {
        self.observed()?;
        let account = self.libc.kin.account;
        let usage: Usage = match who {
            SELF => account.own,
            CHILDREN => account.children,
            _ => return Err(Stop::Errno(INVALID)),
        };
        let bytes = usage.written();
        if self.memory.copy_out(self.files, at, &bytes)? < bytes.len() {
            return Err(Stop::Errno(BAD_ADDRESS));
        }
        Ok(DONE)
    }
}
