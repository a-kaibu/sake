//! `/proc/<番号>/coredump_filter` への書き込み。

use sake_core::host::{Clock, Console, Control};
use sake_files::Process;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::coredump::{CoreFilter, READ};
use sake_mem::guest::len64;

use crate::calls::{Piece, Service, transfer};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 番号 `target` のスレッドのプロセスの `coredump_filter` に、塊を一つずつ書く。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、数でなければ [`CoreFilter::written`] の失敗、終わったプロセスは ESRCH。書けた塊があれば、そこまでの長さ
    /// - 後: 書いた長さは塊の長さの合計 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.disk — 拒む塊の手前まで書いて止まる
    pub(in crate::calls) fn write_core_filter(&mut self, target: Process, pieces: &[Piece]) -> Result<u64, Failure> {
        let process = self.disk.files.owner_of_thread(target.0);
        let mut total = 0_u64;
        for &(at, len) in pieces {
            match self.write_one_filter(process, (at, len)) {
                Ok(()) => total = total.saturating_add(len64(transfer(len))),
                Err(_) if total > 0 => break,
                Err(refused) => return Err(refused),
            }
        }
        Ok(total)
    }

    /// 塊一つを `process` の `coredump_filter` に書く。
    fn write_one_filter(&mut self, process: u32, (at, len): Piece) -> Result<(), Failure> {
        let mut text = [0_u8; READ];
        let wanted = transfer(len).min(text.len());
        let room = text.get_mut(..wanted).ok_or_else(|| state("選び方の長さ"))?;
        if self.memory.copy_in(at, room)? < wanted {
            return Err(Errno::BadAddress.into());
        }
        let filter = CoreFilter::written(room)?;
        self.disk.cores.set(process, filter)?;
        Ok(())
    }
}
