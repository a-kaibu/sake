//! ゲストのメモリの内容と、基準のアクセス経路。
//!
//! 範囲・対応・権限は kome が持ち、内容のバイト列はここ ([`Backings`]) が持つ。全ての実体は、実行器が
//! 用意した一続きの領域 ([`Region`]) の中の、kome の [`LinearLayout`] が決めた重ならない位置に置く
//! (翻訳したブロックの速い経路が、同じ領域を直に読み書きする)。
//! [`Memory`] は、アクセスのたびに [`kome::Kernel::translate`] で実体の中の位置を引く。
//! 一度のアクセスは、範囲の全部が成功するか、何も変えずに失敗するかのどちらかである。

use std::collections::{BTreeMap, BTreeSet};

use kome::{Access, BackingId, CodePages, GuestRange, Kernel, LinearLayout, MapChange, MapGen, MapSource, MemFaultKind, PageSize, ProcessId, Prot, SoftTlb, SpaceObserver};
use sake_cpu::exec::{self, Bus, Cause, MemFault};

use sake_wasm::dispatch::{Generation, MapId};
use sake_wasm::region::Region;

use crate::guest::{Va, len64};

/// 実体の内容と、実体の頁ごとの書き込みの世代 (翻訳したコードの書き換えの検出に使う)。
pub struct Backings {
    /// 実体の領域の中の位置。
    layout: LinearLayout,
    /// 実体の内容を置く領域。
    region: Box<dyn Region>,
    /// プロセスごとの速い経路の表 (翻訳したブロックが直に引く)。作れなかったプロセスには無い。
    tlbs: Tlbs,
    /// 翻訳したコードの元になった実体の頁 (速い経路で書かせない)。
    code: CodePages,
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
/// 実体を置く位置と長さの粒度 (頁)。
const PAGE: PageSize = match PageSize::new(1 << PAGE_BITS) {
    Some(page) => page,
    None => panic!("頁の大きさは 2 の冪"),
};

/// ホストのメモリが足りず、実体の内容を確保できなかった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfHostMemory;

impl Backings {
    /// `region` の先頭から `capacity` バイトまでに実体を置く。
    #[must_use]
    pub fn new(region: Box<dyn Region>, capacity: u64) -> Backings {
        let layout = LinearLayout::new(capacity, PAGE);
        Backings { layout, region, tlbs: Tlbs(BTreeMap::new()), code: CodePages::new(PAGE), writes: BTreeMap::new(), watched: BTreeSet::new(), watched_writes: 0, total: 0, peak: 0 }
    }

    /// 0 で埋めた `len` バイトの内容を、`backing` のものとして領域に置く。もう置いてあれば失敗する。
    pub fn insert(&mut self, backing: BackingId, len: u64) -> Result<(), OutOfHostMemory> {
        let at = self.layout.place(backing, len).map_err(|_| OutOfHostMemory)?.get();
        // 前に置いてあった実体の内容が残っているので消す。
        let placed = match at.checked_add(len) {
            Some(end) => self.region.reserve(end).is_ok() && self.region.zero(at, len),
            None => false,
        };
        if !placed {
            self.layout.release(backing);
            return Err(OutOfHostMemory);
        }
        self.total = self.total.saturating_add(len);
        self.peak = self.peak.max(self.total);
        Ok(())
    }

    /// 内容を解放する ([`kome::Effect::BackingReclaimed`] を受けたとき)。置いてあったかを返す。
    pub fn remove(&mut self, backing: BackingId) -> bool {
        self.code.forget(backing);
        self.writes.retain(|(owner, _), _| *owner != backing);
        self.watched.retain(|(owner, _)| *owner != backing);
        let Some((_, len)) = self.layout.locate(backing) else { return false };
        self.layout.release(backing);
        self.total = self.total.saturating_sub(len);
        true
    }

    /// `process` の `range` に `source` を対応づける (速い経路の表へ知らせる)。
    pub fn map(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, source: MapSource, prot: Prot) -> Result<MapGen, kome::Error> {
        kome::map_observed(kernel, &mut self.tlbs, process, range, source, prot)
    }

    /// `process` の `range` の対応を外す (速い経路の表へ知らせる)。外したバイト数。
    pub fn unmap(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange) -> Result<u64, kome::Error> {
        kome::unmap_observed(kernel, &mut self.tlbs, process, range)
    }

    /// `process` の `range` の権限を `prot` にする (速い経路の表へ知らせる)。
    pub fn protect(&mut self, kernel: &mut Kernel, process: ProcessId, range: GuestRange, prot: Prot) -> Result<MapGen, kome::Error> {
        kome::protect_observed(kernel, &mut self.tlbs, process, range, prot)
    }

    /// `process` のアドレス空間が無くなった ([`kome::Effect::ProcessExited`]。kome が対応を外した)。
    pub fn exited(&mut self, process: ProcessId) {
        self.tlbs.cleared(process);
        self.tlbs.0.remove(&process);
    }

    /// `backing` の `offset` から `len` バイトの、領域の中の位置。実体の外へ出るなら `None`。
    fn position(&self, backing: BackingId, offset: u64, len: usize) -> Option<u64> {
        let (start, size) = self.layout.locate(backing)?;
        offset.checked_add(len64(len)).filter(|end| *end <= size)?;
        start.get().checked_add(offset)
    }

    /// `backing` の `offset` から `out` の長さだけ読む。実体の外へ出るなら `false`。
    fn read(&self, backing: BackingId, offset: u64, out: &mut [u8]) -> bool {
        self.position(backing, offset, out.len()).is_some_and(|at| self.region.read(at, out))
    }

    /// `backing` の `offset` から `data` を書いて数える。実体の外へ出るなら `false`。
    fn write(&mut self, backing: BackingId, offset: u64, data: &[u8]) -> bool {
        let Some(at) = self.position(backing, offset, data.len()) else { return false };
        if !self.region.write(at, data) {
            return false;
        }
        self.wrote(backing, offset, len64(data.len()));
        true
    }

    /// 同時に確保していたバイト数の最大。
    #[must_use]
    pub const fn peak_bytes(&self) -> u64 {
        self.peak
    }

    /// `backing` の内容の全体を `contents` にする (長さが違えば `false`)。
    pub fn fill(&mut self, backing: BackingId, contents: &[u8]) -> bool {
        self.layout.locate(backing).is_some_and(|(_, len)| len == len64(contents.len())) && self.write(backing, 0, contents)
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

    /// 置いてある実体の数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.layout.len()
    }

    /// 一つも置いていないか。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layout.is_empty()
    }

    /// 確保してあるバイト数の合計。
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.total
    }
}

/// 全てのプロセスの速い経路の表。対応の変更は、変わったプロセスの表だけが受け取る。
struct Tlbs(BTreeMap<ProcessId, Table>);

/// 一つのプロセスの速い経路の表。
struct Table(SoftTlb<u32>);

impl Tlbs {
    /// `process` の表。無ければ作る。作れなければ (ホストのメモリが足りない) `None` で、そのプロセスの
    /// ブロックのアクセスは全て遅い経路を通り、翻訳したコードは置かない ([`Memory::protect_code`])。
    fn table(&mut self, process: ProcessId) -> Option<&mut SoftTlb<u32>> {
        match self.0.entry(process) {
            std::collections::btree_map::Entry::Occupied(table) => Some(&mut table.into_mut().0),
            std::collections::btree_map::Entry::Vacant(room) => {
                let slots = usize::try_from(sake_wasm::abi::TLB_SLOTS).ok()?;
                Some(&mut room.insert(Table(SoftTlb::new(process, PAGE, slots).ok()?)).0)
            }
        }
    }
}

impl sake_wasm::dispatch::FastTable for Table {
    fn slots(&self) -> u32 {
        u32::try_from(self.0.entries().len()).unwrap_or(0)
    }

    fn host_addr(&self) -> usize {
        self.0.entries().as_ptr().addr()
    }

    fn copy_to(&self, out: &mut [u8]) -> bool {
        let words = self.0.entries().iter().flat_map(|entry| [entry.read(), entry.write(), entry.addend()]);
        let (chunks, rest) = out.as_chunks_mut::<4>();
        let mut chunks = chunks.iter_mut();
        for word in words {
            let Some(chunk) = chunks.next() else { return false };
            *chunk = word.to_le_bytes();
        }
        chunks.next().is_none() && rest.is_empty()
    }
}

impl SpaceObserver for Tlbs {
    fn changed(&mut self, process: ProcessId, generation: MapGen, change: MapChange) {
        if let Some(table) = self.0.get_mut(&process) {
            table.0.changed(process, generation, change);
        }
    }

    fn cleared(&mut self, process: ProcessId) {
        if let Some(table) = self.0.get_mut(&process) {
            table.0.cleared(process);
        }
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

    /// 頁 `page` の全体が一つのマッピングで一つの実体の一続きの区間に見えていれば、その実体・位置・
    /// 権限。
    fn page_mapping(&self, page: u32) -> Option<MapId> {
        let first = u64::from(page) << PAGE_BITS;
        let last = first.saturating_add((1 << PAGE_BITS) - 1);
        let mapping = self.kernel.mapping_at(self.process, kome::GuestAddr::new(first)).ok().flatten()?;
        let range = mapping.range();
        if range.last().get() < last {
            return None;
        }
        let kome::MapSource::Backing { backing, offset } = mapping.source() else { return None };
        let offset = offset.get().checked_add(first.checked_sub(range.start().get())?)?;
        let backing = (u64::from(backing.slot()) << 32) | u64::from(backing.generation());
        let prot = mapping.prot();
        let bits = [(Access::Read, 1u8), (Access::Write, 2), (Access::Execute, 4)].into_iter().filter(|(access, _)| prot.allows(*access)).fold(0u8, |all, (_, bit)| all | bit);
        Some(MapId::Page { backing, offset, prot: bits })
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
            let (backing, offset) = (span.backing(), span.offset().get());
            let until = done.saturating_add(piece);
            let moved = match &mut transfer {
                Transfer::Probe => self.backings.position(backing, offset, piece).is_some(),
                Transfer::Load(out) => out.get_mut(done..until).is_some_and(|target| self.backings.read(backing, offset, target)),
                Transfer::Store(data) => data.get(done..until).is_some_and(|source| self.backings.write(backing, offset, source)),
            };
            if !moved {
                return Err(self.fail(missing, fault_addr, access));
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
    /// 対応と保護は、頁の全体が一つのマッピングの実体の区間なら、その実体・位置・権限 ([`MapId::Page`])、
    /// でなければ kome のアドレス空間の世代。内容の世代はその頁に見えている実体の頁の書き込みの数の和
    /// (どれかの書き込みで必ず増える)。kome がこのプロセスを知らないなら、どの世代とも違う値を返し、
    /// 次のアクセスが障害として止まる。
    fn generation(&self, page: u32) -> Generation {
        let unknown = Generation { map: MapId::Space(u64::MAX), contents: u64::MAX };
        let Ok(space) = self.kernel.map_generation(self.process) else { return unknown };
        let map = self.page_mapping(page).unwrap_or(MapId::Space(space.get()));
        let mut contents = 0u64;
        let walked = self.pieces(page, |backing, offset, len| {
            contents = contents.saturating_add(self.backings.written(backing, offset, len));
        });
        if walked.is_err() {
            return unknown;
        }
        Generation { map, contents }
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

    fn fast(&self) -> Option<sake_wasm::dispatch::Fast<'_>> {
        let table = self.backings.tlbs.0.get(&self.process)?;
        Some(sake_wasm::dispatch::Fast { table, region: self.backings.region.base() })
    }

    fn missed(&mut self, addr: u32, write: bool) {
        let access = if write { Access::Write } else { Access::Read };
        let Backings { tlbs, layout, code, .. } = &mut *self.backings;
        if let Some(tlb) = tlbs.table(self.process) {
            // 載せられない (遅い経路のままの) 頁も、アクセスそのものは遅い経路で済んでいる。
            tlb.fill(self.kernel, layout, code, kome::GuestAddr::new(u64::from(addr)), access).ok();
        }
    }

    fn protect_code(&mut self, page: u32) -> bool {
        let Backings { tlbs, code, .. } = &mut *self.backings;
        let Some(tlb) = tlbs.table(self.process) else { return false };
        let Ok(protected) = tlb.protect_code(self.kernel, code, kome::GuestAddr::new(u64::from(page) << PAGE_BITS)) else { return false };
        // 同じ実体を見せている他のプロセスの表でも、書き込みの側を空ける。
        for (process, other) in &mut tlbs.0 {
            if *process != self.process {
                other.0.bar_writes(protected);
            }
        }
        true
    }

    fn release_code(&mut self) {
        self.backings.code = CodePages::new(PAGE);
    }

    /// 実行の識別 (ホストが実行ごとに出す) とプロセス。
    fn space(&self) -> sake_wasm::dispatch::Space {
        let process = (u64::from(self.process.slot()) << 32) | u64::from(self.process.generation());
        sake_wasm::dispatch::Space(self.process.issuer().get(), process)
    }
}
