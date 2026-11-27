//! ゲストのメモリの内容と、基準のアクセス経路。
//!
//! 範囲・対応・権限は kome が持ち、内容のバイト列はここ ([`Backings`]) が持つ。
//! [`Memory`] は、アクセスのたびに [`kome::Kernel::translate`] で実体の中の位置を引く。
//! 一度のアクセスは、範囲の全部が成功するか、何も変えずに失敗するかのどちらかである。

use std::collections::BTreeMap;

use kome::{Access, BackingId, Kernel, MemFaultKind, ProcessId};
use sake_cpu::exec::{self, Bus, Cause, MemFault};

use crate::guest::{Va, len64};

/// 実体の内容。
#[derive(Debug, Default)]
pub struct Backings {
    bytes: BTreeMap<BackingId, Vec<u8>>,
}

/// ホストのメモリが足りず、実体の内容を確保できなかった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfHostMemory;

impl Backings {
    /// 0 で埋めた `len` バイトの内容を、`backing` のものとして確保する。
    pub fn insert(&mut self, backing: BackingId, len: u64) -> Result<(), OutOfHostMemory> {
        let len = usize::try_from(len).map_err(|_| OutOfHostMemory)?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(len).map_err(|_| OutOfHostMemory)?;
        bytes.resize(len, 0);
        self.bytes.insert(backing, bytes);
        Ok(())
    }

    /// 内容を解放する。確保してあったかを返す。
    pub fn remove(&mut self, backing: BackingId) -> bool {
        self.bytes.remove(&backing).is_some()
    }

    /// 内容。
    #[must_use]
    pub fn get(&self, backing: BackingId) -> Option<&[u8]> {
        self.bytes.get(&backing).map(Vec::as_slice)
    }

    /// 書き換えられる内容。
    pub fn get_mut(&mut self, backing: BackingId) -> Option<&mut [u8]> {
        self.bytes.get_mut(&backing).map(Vec::as_mut_slice)
    }

    /// 確保してある実体の数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// 一つも確保していないか。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// 確保してあるバイト数の合計。
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.bytes.values().map(|bytes| len64(bytes.len())).fold(0, u64::saturating_add)
    }
}

/// メモリの経路そのものの障害。ゲストのアクセスの失敗 ([`MemFault`]) とは別である。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryBroken {
    /// kome が失敗を返した。
    Kernel(kome::Error),
    /// kome が指した実体の内容が無い、または短い。
    MissingContents(BackingId),
}

/// 一つのプロセスのメモリへのアクセス。
pub struct Memory<'a> {
    kernel: &'a Kernel,
    process: ProcessId,
    backings: &'a mut Backings,
    broken: Option<MemoryBroken>,
    /// 最後に失敗したゲストのアクセスの、kome から見た理由 (実行器の止まった理由として返す)。
    fault: Option<kome::MemFault>,
}

/// アクセスの向き。
enum Transfer<'a> {
    /// 権限の確認だけ。
    Probe,
    Load(&'a mut [u8]),
    Store(&'a [u8]),
}

impl<'a> Memory<'a> {
    /// `process` のメモリへのアクセスを作る。
    pub fn new(kernel: &'a Kernel, process: ProcessId, backings: &'a mut Backings) -> Memory<'a> {
        Memory { kernel, process, backings, broken: None, fault: None }
    }

    /// 経路そのものの障害が起きていれば、それを返す。起きたアクセスは fault として返っている。
    #[must_use]
    pub const fn broken(&self) -> Option<MemoryBroken> {
        self.broken
    }

    /// 最後に失敗したゲストのアクセスの、kome から見た理由。
    #[must_use]
    pub const fn fault(&self) -> Option<kome::MemFault> {
        self.fault
    }

    fn fail(&mut self, broken: MemoryBroken, addr: u32, access: exec::Access) -> MemFault {
        self.broken.get_or_insert(broken);
        MemFault { addr, access, cause: Cause::NotPresent }
    }

    /// `addr` から `len` バイトを、マッピングの境界ごとに区切ってたどる。
    fn walk(&mut self, addr: u32, len: usize, access: exec::Access, mut transfer: Transfer<'_>) -> Result<(), MemFault> {
        let wanted = match access {
            exec::Access::Read => Access::Read,
            exec::Access::Write => Access::Write,
            exec::Access::Execute => Access::Execute,
        };
        let mut done = 0usize;
        while done < len {
            let rest = len.saturating_sub(done);
            // 32 ビットを越えた先には何も無い。越えたアドレスは kome が「マッピングなし」と答える。
            let at = u64::from(addr).saturating_add(len64(done));
            let fault_addr = u32::try_from(at).unwrap_or(u32::MAX);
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
                        MemFaultKind::Denied => Cause::Protection,
                    };
                    return Err(MemFault { addr: fault_addr, access, cause });
                }
                Err(error) => return Err(self.fail(MemoryBroken::Kernel(error), fault_addr, access)),
            };
            let piece = usize::try_from(span.bytes()).unwrap_or(usize::MAX).min(rest);
            let missing = MemoryBroken::MissingContents(span.backing());
            let start = usize::try_from(span.offset().get()).unwrap_or(usize::MAX);
            let end = start.saturating_add(piece);
            let until = done.saturating_add(piece);
            match &mut transfer {
                Transfer::Probe => {
                    let present = self.backings.get(span.backing()).is_some_and(|bytes| bytes.get(start..end).is_some());
                    if !present {
                        return Err(self.fail(missing, fault_addr, access));
                    }
                }
                Transfer::Load(out) => {
                    let source = self.backings.get(span.backing()).and_then(|bytes| bytes.get(start..end));
                    match (source, out.get_mut(done..until)) {
                        (Some(source), Some(target)) => target.copy_from_slice(source),
                        (None, _) | (_, None) => return Err(self.fail(missing, fault_addr, access)),
                    }
                }
                Transfer::Store(data) => {
                    let target = self.backings.get_mut(span.backing()).and_then(|bytes| bytes.get_mut(start..end));
                    match (target, data.get(done..until)) {
                        (Some(target), Some(source)) => target.copy_from_slice(source),
                        (None, _) | (_, None) => return Err(self.fail(missing, fault_addr, access)),
                    }
                }
            }
            done = until;
        }
        Ok(())
    }

    /// `addr` から `len` バイトへ `access` できるかを確かめる。内容は読まない。
    pub fn probe(&mut self, addr: Va, len: usize, access: exec::Access) -> Result<(), MemFault> {
        self.walk(addr.get(), len, access, Transfer::Probe)
    }

    /// `addr` から `out` の長さだけ読む。
    pub fn read(&mut self, addr: Va, out: &mut [u8]) -> Result<(), MemFault> {
        self.walk(addr.get(), out.len(), exec::Access::Read, Transfer::Probe)?;
        self.walk(addr.get(), out.len(), exec::Access::Read, Transfer::Load(out))
    }

    /// `addr` から `data` を書く。
    pub fn write(&mut self, addr: Va, data: &[u8]) -> Result<(), MemFault> {
        self.walk(addr.get(), data.len(), exec::Access::Write, Transfer::Probe)?;
        self.walk(addr.get(), data.len(), exec::Access::Write, Transfer::Store(data))
    }

    /// 32 ビットの値を読む。
    pub fn read_u32(&mut self, addr: Va) -> Result<u32, MemFault> {
        let mut bytes = [0; 4];
        self.read(addr, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 32 ビットの値を書く。
    pub fn write_u32(&mut self, addr: Va, value: u32) -> Result<(), MemFault> {
        self.write(addr, &value.to_le_bytes())
    }

    /// 0 で終わるバイト列を、終わりの 0 を含めずに読む。`limit` バイト読んでも終わらなければ `None`。
    pub fn read_c_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, MemFault> {
        let mut text = Vec::new();
        let mut at = addr;
        while text.len() < limit {
            let mut byte = [0];
            self.read(at, &mut byte)?;
            let [byte] = byte;
            if byte == 0 {
                return Ok(Some(text));
            }
            text.push(byte);
            at = at.wrapping_add(1);
        }
        Ok(None)
    }
}

impl Bus for Memory<'_> {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.read(Va::new(addr), out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.walk(addr, out.len(), exec::Access::Execute, Transfer::Probe)?;
        self.walk(addr, out.len(), exec::Access::Execute, Transfer::Load(out))
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.write(Va::new(addr), data)
    }
}
