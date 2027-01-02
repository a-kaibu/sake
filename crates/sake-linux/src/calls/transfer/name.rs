//! `/proc/<番号>/comm` への書き込み。

use sake_core::host::{Clock, Console, Control};
use sake_files::Process;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mem::guest::len64;

use crate::calls::{Piece, Service, transfer};
use crate::end::state;
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// プロセス `process` の `comm` へ `pieces` を書く。塊ごとに一度の書き込みで、名前は最後の塊になる (Linux の `comm_write`)。
    ///
    /// # 契約
    /// - 拒む: 持ち主がもう居なければ ESRCH、呼んだプロセスでなければ EINVAL、一つ目の塊を読めなければ EFAULT
    /// - 後: 名前は塊の先頭の 15 バイトまで。書いた長さは塊の長さの合計で、位置は変わらない @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.thread, self.memory, self.disk — 読めない塊の手前まで書いて止まる
    #[flux_rs::spec(fn(&mut Self, Process, &[Piece]) -> Result<u64, Failure>)]
    pub(super) fn write_name(&mut self, process: Process, pieces: &[Piece]) -> Result<u64, Failure> {
        self.may_rename(process.0)?;
        let mut total = 0_u64;
        for &(at, len) in pieces {
            let mut text = [0_u8; 15];
            let wanted = transfer(len).min(text.len());
            let room = text.get_mut(..wanted).ok_or_else(|| state("名前の長さ"))?;
            if self.memory.copy_in(at, room)? < wanted {
                if total > 0 {
                    break;
                }
                return Err(Errno::BadAddress.into());
            }
            self.rename_thread(process.0, text.get(..wanted).ok_or_else(|| state("名前の長さ"))?);
            total = total.saturating_add(len64(transfer(len)));
        }
        // (Linux の `comm` への書き込みは、位置を進めない)
        Ok(total)
    }
}
