//! kill(2)。`raise` もこれを呼ぶ。

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::signal::{self, Sent};
use sake_process::input::Input;

use super::{Answer, DONE, Service, Stop};
use crate::end::Case;

/// 無い番号の errno (EINVAL)。
const INVALID: u8 = 22;

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// 自分へシグナル `number` を送る。動作を替える呼び出し (sigaction など) は扱わないので、どれも既定の動き。
    #[flux_rs::spec(fn(&Self, i32, i32) -> Result<(u64, u64), Stop>)]
    pub(super) fn kill(&self, pid: i32, number: i32) -> Answer {
        if pid != self.files.process().0.cast_signed() {
            return Err(Stop::Unmeasured(Case::Signal));
        }
        match signal::sent(number) {
            Sent::Dropped => Ok(DONE),
            Sent::Ends(signal) => Err(Stop::Signaled(signal)),
            Sent::Stops => Err(Stop::Unmeasured(Case::Signal)),
            Sent::Invalid => Err(Stop::Errno(INVALID)),
        }
    }
}
