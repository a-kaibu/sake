//! ゲストのメモリの内容と、基準のアクセス経路。
//!
//! 範囲・対応・権限は kome が持ち、内容のバイト列はここ ([`Backings`]) が持つ。
//! [`Memory`] は、アクセスのたびに [`kome::Kernel::translate`] で実体の中の位置を引く。
//! 一度のアクセスは、範囲の全部が成功するか、何も変えずに失敗するかのどちらかである。

use std::collections::{BTreeMap, BTreeSet};

use kome::{Access, BackingId, Kernel, MemFaultKind, ProcessId};
use sake_cpu::exec::{self, Bus, Cause, MemFault};

use sake_wasm::dispatch::Generation;

use crate::guest::{Va, len64};

/// 実体の内容と、実体の頁ごとの書き込みの世代 (翻訳したコードの書き換えの検出に使う)。
#[derive(Debug, Default)]
pub struct Backings {
    bytes: BTreeMap<BackingId, Vec<u8>>,
    /// (実体、実体の中の頁) ごとの書き込みの数。書いたことの無い頁は 0。
    writes: BTreeMap<(BackingId, u64), u64>,
    /// 見張っている (実体、実体の中の頁) と、それらへの書き込みの数 (つないだブロックの書き換えの検出)。
    watched: BTreeSet<(BackingId, u64)>,
    watched_writes: u64,
    /// 確保してあるバイト数の合計と、その最大。
    total: u64,
    peak: u64,
}

/// 頁の大きさのビット数 (翻訳したブロックの頁と同じ)。
const PAGE_BITS: u32 = sake_wasm::dispatch::PAGE_BITS;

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
        if let Some(old) = self.bytes.insert(backing, bytes) {
            self.total = self.total.saturating_sub(len64(old.len()));
        }
        self.total = self.total.saturating_add(len64(len));
        self.peak = self.peak.max(self.total);
        Ok(())
    }

    /// 内容を解放する。確保してあったかを返す。
    pub fn remove(&mut self, backing: BackingId) -> bool {
        self.writes.retain(|(owner, _), _| *owner != backing);
        self.watched.retain(|(owner, _)| *owner != backing);
        let Some(old) = self.bytes.remove(&backing) else { return false };
        self.total = self.total.saturating_sub(len64(old.len()));
        true
    }

    /// 同時に確保していたバイト数の最大。
    #[must_use]
    pub const fn peak_bytes(&self) -> u64 {
        self.peak
    }

    /// 内容。
    #[must_use]
    pub fn get(&self, backing: BackingId) -> Option<&[u8]> {
        self.bytes.get(&backing).map(Vec::as_slice)
    }

    /// `backing` の内容の全体を `contents` にする (長さが違えば `false`)。
    pub fn fill(&mut self, backing: BackingId, contents: &[u8]) -> bool {
        let Some(bytes) = self.bytes.get_mut(&backing).filter(|bytes| bytes.len() == contents.len()) else { return false };
        bytes.copy_from_slice(contents);
        self.wrote(backing, 0, len64(contents.len()));
        true
    }

    /// `backing` の `offset` から `len` バイトを書いたことを数える。
    fn wrote(&mut self, backing: BackingId, offset: u64, len: u64) {
        if len == 0 {
            return;
        }
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        for page in (offset >> PAGE_BITS)..=last {
            let count = self.writes.entry((backing, page)).or_insert(0);
            *count = count.saturating_add(1);
            if self.watched.contains(&(backing, page)) {
                self.watched_writes = self.watched_writes.saturating_add(1);
            }
        }
    }

    /// `backing` の `offset` から `len` バイトにかかる頁の書き込みの数の和。
    fn written(&self, backing: BackingId, offset: u64, len: u64) -> u64 {
        let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
        self.writes.range((backing, offset >> PAGE_BITS)..=(backing, last)).map(|(_, count)| *count).fold(0, u64::saturating_add)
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
        self.total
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

    /// 頁 `page` に見えている実体の部分を (実体、実体の中の位置、バイト数) で順に `each` へ渡す。
    /// kome がこのプロセスを知らなければ失敗する。
    fn pieces(&self, page: u32, mut each: impl FnMut(BackingId, u64, u64)) -> Result<(), kome::Error> {
        let first = u64::from(page) << PAGE_BITS;
        let last = first.saturating_add((1 << PAGE_BITS) - 1);
        let mut at = first;
        while at <= last {
            let next = self.kernel.next_mapping(self.process, kome::GuestAddr::new(at))?;
            let Some(mapping) = next.filter(|mapping| mapping.range().start().get() <= last) else { break };
            let start = mapping.range().start().get().max(at);
            let end = mapping.range().last().get().min(last);
            if let kome::MapSource::Backing { backing, offset } = mapping.source() {
                let skipped = start.saturating_sub(mapping.range().start().get());
                each(backing, offset.get().saturating_add(skipped), end.saturating_sub(start).saturating_add(1));
            }
            at = end.saturating_add(1);
        }
        Ok(())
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
                    let target = self.backings.bytes.get_mut(&span.backing()).and_then(|bytes| bytes.get_mut(start..end));
                    match (target, data.get(done..until)) {
                        (Some(target), Some(source)) => target.copy_from_slice(source),
                        (None, _) | (_, None) => return Err(self.fail(missing, fault_addr, access)),
                    }
                    self.backings.wrote(span.backing(), span.offset().get(), len64(piece));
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

impl sake_wasm::dispatch::Backing for Memory<'_> {
    /// 対応と保護の世代は kome のアドレス空間の世代、内容の世代はその頁に見えている実体の頁の
    /// 書き込みの数の和 (どれかの書き込みで必ず増える)。kome がこのプロセスを知らないなら、
    /// どの世代とも違う値を返し、次のアクセスが障害として止まる。
    fn generation(&self, page: u32) -> Generation {
        let unknown = Generation { map: u64::MAX, contents: u64::MAX };
        let Ok(map) = self.kernel.map_generation(self.process) else { return unknown };
        let mut contents = 0u64;
        let walked = self.pieces(page, |backing, offset, len| {
            contents = contents.saturating_add(self.backings.written(backing, offset, len));
        });
        if walked.is_err() {
            return unknown;
        }
        Generation { map: map.get(), contents }
    }

    /// 頁 `page` に見えている実体の頁を見張る。kome がこのプロセスを知らないなら何も見張らない
    /// (その頁の世代は [`Self::generation`] がどれとも違う値で返し、ブロックは入口で捨てられる)。
    fn watch(&mut self, page: u32) {
        let mut seen = Vec::new();
        if self.pieces(page, |backing, offset, len| seen.push((backing, offset, len))).is_err() {
            return;
        }
        for (backing, offset, len) in seen {
            let last = offset.saturating_add(len.saturating_sub(1)) >> PAGE_BITS;
            for at in (offset >> PAGE_BITS)..=last {
                self.backings.watched.insert((backing, at));
            }
        }
    }

    fn unwatch(&mut self) {
        self.backings.watched.clear();
    }

    fn watched_writes(&self) -> u64 {
        self.backings.watched_writes
    }

    /// 実行の識別 (ホストが実行ごとに出す) とプロセス。
    fn space(&self) -> sake_wasm::dispatch::Space {
        let process = (u64::from(self.process.slot()) << 32) | u64::from(self.process.generation());
        sake_wasm::dispatch::Space(self.process.issuer().get(), process)
    }
}
