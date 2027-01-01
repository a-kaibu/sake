//! getcpu(2)。

use super::*;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// getcpu(2)。sake のプロセスは番号 0 の CPU (節 0) で動く (sched_getaffinity の答えと同じ)。番地が 0 の答えは書かない。
    ///
    /// # 契約
    /// - 拒む: 書けなければ EFAULT
    /// - 後: CPU と節の番号を書いて 0 @test(sake-linux::native x86_64_handlers_run_like_linux)
    /// - 失敗: 変えうる self.memory — CPU の番号を書いた後で断る
    pub(super) fn current_processor(&mut self, processor: u64, node: u64) -> Result<u64, Failure> {
        for at in [processor, node] {
            if at != 0 && self.memory.copy_out(at, &0_u32.to_le_bytes())? < 4 {
                return Err(Errno::BadAddress.into());
            }
        }
        Ok(0)
    }
}
