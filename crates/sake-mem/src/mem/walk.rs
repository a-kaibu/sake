//! 頁をまたぐ読み書きの分け方。

use super::*;

impl Memory<'_> {
    /// `addr` から `len` バイトを、マッピングの境界ごとに区切ってたどる。
    #[flux_rs::spec(fn(&mut Self, Addr64, usize, exec::Access, Transfer) -> Result<(), MemFault<Addr64>>)]
    pub(super) fn walk(&mut self, addr: Addr64, len: usize, access: exec::Access, mut transfer: Transfer<'_>) -> Result<(), MemFault<Addr64>> {
        let wanted = wanted(access);
        let mut done = 0usize;
        while done < len {
            let rest = len.saturating_sub(done);
            // プロセスの番地の幅を越えた先には何も無い。越えたアドレスは kome が「マッピングなし」と答える。
            let at = addr.get().saturating_add(len64(done));
            let fault_addr = Addr64::new(at);
            let Some(range) = kome::GuestRange::new(kome::GuestAddr::new(at), len64(rest)) else {
                self.fault = Some(kome::MemFault::new(kome::GuestAddr::new(at), MemFaultKind::Unmapped));
                return Err(MemFault { addr: fault_addr, access, cause: Cause::NotPresent });
            };
            let span = match self.kernel.translate(self.process, range, wanted) {
                Ok(Ok(span)) => span,
                Ok(Err(fault)) => {
                    self.fault = Some(fault);
                    let cause = match fault.kind() {
                        MemFaultKind::Unmapped | MemFaultKind::Reserved => Cause::NotPresent,
                        // 書き込み時の複製のページは、実行器の止まった理由 (self.fault) を見て、互換層がページを写してから同じアクセスをやり直す。
                        MemFaultKind::Denied | MemFaultKind::CopyOnWrite => Cause::Protection,
                        MemFaultKind::Guarded => {
                            self.guarded.get_or_insert(fault.addr());
                            Cause::Guard
                        }
                    };
                    return Err(MemFault { addr: fault_addr, access, cause });
                }
                Err(error) => return Err(self.fail(MemoryBroken::Kernel(error), fault_addr, access)),
            };
            let piece = usize::clamped(span.bytes()).min(rest);
            let missing = MemoryBroken::MissingContents(span.backing());
            let (backing, offset) = (span.backing(), span.offset().get());
            let until = done.saturating_add(piece);
            let moved = match &mut transfer {
                Transfer::Probe => self.backings.position(backing, offset, piece).is_some(),
                Transfer::Load(out) => out.get_mut(done..until).is_some_and(|target| self.backings.read(&*self.region, backing, offset, target)),
                Transfer::Store(data) => data.get(done..until).is_some_and(|source| self.keep_before(backing, offset, source.len()) && self.backings.write(&mut *self.region, backing, offset, source)),
            };
            if !moved {
                return Err(self.fail(missing, fault_addr, access));
            }
            if let Transfer::Store(_) = transfer {
                self.backings.copies.wrote(backing, offset, piece);
            }
            done = until;
        }
        Ok(())
    }

    /// `addr` から `len` バイトへ `access` できるかを確かめる。内容は読まない。
    ///
    /// # 契約
    /// - 拒む: 範囲のどこかが見えないか `access` を許さなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 範囲の全てへ `access` できる (内容は読まない) @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    #[flux_rs::spec(fn(&mut Self, Va, usize, exec::Access) -> Result<(), MemFault>)]
    pub fn probe(&mut self, addr: Va, len: usize, access: exec::Access) -> Result<(), MemFault> {
        let wanted = wanted(access);
        if self.through_table::<u32>(u64::from(addr.get()), len, wanted, &mut Transfer::Probe) {
            return Ok(());
        }
        self.walk(wide(addr.get()), len, access, Transfer::Probe).map_err(narrow)
    }
}
