//! 終わる thread の robust futex を片付ける。

use super::*;

/// robust futex の並びを読み書きし、待ち手を起こすメモリ。
pub(super) struct Robust<'a, M: Machine> {
    pub(super) memory: ProcessMemory<'a, M::Region>,
    pub(super) space: ProcessId,
    pub(super) futexes: &'a mut Futexes,
    /// 読み書きの間の kome の失敗。並びをたどるのをやめて、実行を止める。
    pub(super) failed: Option<End>,
}

impl<M: Machine> robust::Memory for Robust<'_, M> {
    fn pointer(&mut self, at: u64) -> Option<u64> {
        let mut bytes = [0; 8];
        let field = bytes.get_mut(..M::ABI.word())?;
        if !M::ABI.reaches(at, len64(field.len())) {
            return None;
        }
        match self.memory.copy_in(at, field) {
            Ok(read) if read == field.len() => Some(u64::from_le_bytes(bytes)),
            Ok(_) => None,
            Err(end) => {
                self.failed = Some(end);
                None
            }
        }
    }

    fn word(&mut self, at: u64) -> Option<u32> {
        let mut bytes = [0; 4];
        if !M::ABI.reaches(at, 4) {
            return None;
        }
        match self.memory.copy_in(at, &mut bytes) {
            Ok(4) => Some(u32::from_le_bytes(bytes)),
            Ok(_) => None,
            Err(end) => {
                self.failed = Some(end);
                None
            }
        }
    }

    fn store(&mut self, at: u64, value: u32) -> bool {
        match self.memory.copy_out(at, &value.to_le_bytes()) {
            Ok(written) => written == 4,
            Err(end) => {
                self.failed = Some(end);
                false
            }
        }
    }

    fn wake(&mut self, at: u64) {
        // (カーネルは共有の鍵で起こす。自分だけの鍵で待つ者は起きない)
        let key = calls::shared_key(&self.memory, self.space, at);
        wake_one(self.futexes, key);
    }
}

/// カーネルがスレッドの終わりに起こすのと同じに、`key` の列の待ち手を一つ起こす。
pub(super) fn wake_one(futexes: &mut Futexes, key: Key<ProcessId>) {
    let Futexes { waiters, order } = futexes;
    waiters.wake(key, Wake { wanted: 1, bitset: u32::MAX }, order);
}
