//! 時計の調整の呼び出し (`adjtimex`・`clock_adjtime`)。

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::adjtime::{self, Asked, Layout, Now};

use super::since_1970;
use crate::calls::Service;
use crate::end::Case;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// adjtimex(2) と clock_adjtime(2)。`clock` は後者の時計の番号。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、時計と旗の誤りは [`adjtime`] の通り。特権のある利用者が変えるのは扱わない使い方
    /// - 後: `at` に同期していない時計の様子を書き、TIME_ERROR @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — 前の部分を書いた後で断る
    pub(in crate::calls) fn adjust_time(&mut self, clock: Option<u32>, at: u64, layout: Layout) -> Result<u64, Failure> {
        let mut record = self.read_all(at, layout.size())?;
        if let Some(clock) = clock {
            adjtime::adjustable(clock)?;
        }
        let mut modes = [0; 4];
        for (to, from) in modes.iter_mut().zip(&record) {
            *to = *from;
        }
        match adjtime::asked(u32::from_le_bytes(modes), self.identity().superuser())? {
            Asked::Read => {}
            Asked::Change => return Err(Failure::Unsupported(Case::Administration)),
        }
        let now = since_1970(self.host.wall());
        adjtime::answer(layout, &mut record, Now { seconds: now.seconds, microseconds: now.nanos / 1000 });
        self.write_all(at, &record)?;
        Ok(adjtime::UNSYNCHRONIZED)
    }
}
