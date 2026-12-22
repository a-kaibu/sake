//! プロセスのアドレス空間: kome の対応づけと、内容の実体をまとめて変える。OS ごとの置き方や番号は知らない。

use kome::{Access, AddrWidth, BackingOffset, GuestAddr, GuestRange, Kernel, MapSource, MemFault, PageSize, ProcessId, Prot, Resource, RunPermit};
use sake::end::{Broken, or_limit};
use sake::guest::{PAGE, Va, host_len};
use sake::mem::{Backings, Memory, Reclaimed};
use sake::run::Executor;
use sake_cpu::Cpu;
use sake_cpu::exec::Ran;
use sake_guestmem::region::Region;

use crate::end::{End, state};

/// 一つのプロセスのアドレス空間。実行器が作った領域 `R` に内容を置く。
pub struct Space<R> {
    /// kome。
    pub(crate) kernel: Kernel,
    process: ProcessId,
    backings: Backings,
    region: R,
}

/// kome の結果を、資源の上限と、実行を止める失敗に分ける。
///
/// # 契約
/// - 拒む: 資源の上限でない kome の失敗なら `Err(End)`
/// - 後: 成功なら `Ok(Ok(値))`、資源の上限なら `Ok(Err(資源))`
/// - 失敗: 何も変えない
fn limited<T>(result: Result<T, kome::Error>) -> Result<Result<T, Resource>, End> {
    match or_limit(result) {
        Ok(value) => Ok(value),
        Err(sake::end::End::Broken(broken)) => Err(End::Broken(broken)),
        Err(_) => Err(state("kome の失敗が内部の障害でない")),
    }
}

/// `start` から `end` (含まない) までの範囲。
///
/// # 契約
/// - 拒む: 空なら内部の状態の誤り
/// - 後: `start` から `end` の前までの範囲
///
/// 篩型で絞らない: 番地はどの値でも (空なら断る)
#[flux_rs::spec(fn(u64, u64) -> Result<GuestRange, End>)]
fn range(start: u64, end: u64) -> Result<GuestRange, End> {
    end.checked_sub(start).and_then(|len| GuestRange::new(GuestAddr::new(start), len)).ok_or(state("空の範囲"))
}

impl<R: Region> Space<R> {
    /// 空のアドレス空間を持つプロセスを `kernel` に作る。
    ///
    /// # 契約
    /// - 拒む: プロセスか実体の表を作れなければ `End`
    /// - 後: 32 ビットの空のアドレス空間 @test(run_native_guests_like_linux)
    pub(crate) fn new(mut kernel: Kernel, region: R) -> Result<Space<R>, End> {
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let capacity = kernel.limits().backing_bytes();
        let backings = Backings::new(&mut kernel, capacity)?;
        let (process, _) = kernel.create_process(AddrWidth::Bits32, page)?;
        Ok(Space { kernel, process, backings, region })
    }

    /// プロセス。
    ///
    /// # 契約
    /// - 後: このアドレス空間のプロセス
    pub(crate) const fn process(&self) -> ProcessId {
        self.process
    }

    /// 同時に置いていた内容のバイト数の最大。
    ///
    /// # 契約
    /// - 後: 同時に置いていたバイト数の最大
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub(crate) const fn peak_bytes(&self) -> u64 {
        self.backings.peak_bytes()
    }

    /// 全ての内容を放したか。
    ///
    /// # 契約
    /// - 後: 内容の台帳が空なら真
    pub(crate) fn is_released(&self) -> bool {
        self.backings.is_empty()
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 全て読めれば真 @test(run_native_guests_like_linux)
    /// - 変える: out, self.backings, self.region
    /// - 失敗: 変えうる out, self.backings, self.region — 読む途中で経路が壊れる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Va, &mut [u8]) -> Result<bool, End>)]
    pub(crate) fn read(&mut self, at: Va, out: &mut [u8]) -> Result<bool, End> {
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region);
        let read = memory.read(at, out).is_ok();
        sound(&memory).map(|()| read)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `End`
    /// - 後: 全て書ければ真 @test(run_native_guests_like_linux)
    /// - 変える: self.backings, self.region
    /// - 失敗: 変えうる self.backings, self.region — 書く途中で経路が壊れる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, Va, &[u8]) -> Result<bool, End>)]
    pub(crate) fn write(&mut self, at: Va, data: &[u8]) -> Result<bool, End> {
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region);
        let written = memory.write(at, data).is_ok();
        sound(&memory).map(|()| written)
    }

    /// 実行権 `permit` で、このメモリの上で `cpu` を `budget` 個の命令まで `executor` に実行させる。
    ///
    /// # 契約
    /// - 前: `permit` はこのプロセスのスレッドの、今貸し出されている実行権 @caller
    /// - 拒む: 実行器かメモリの経路の障害なら `End`
    /// - 後: 実行した結果と、最後に失敗したアクセスの理由 @test(run_native_guests_like_linux)
    /// - 変える: cpu, executor, self.backings, self.region
    /// - 失敗: 変えうる cpu, executor, self.backings, self.region — 実行の途中で経路が壊れる
    ///
    /// 篩型で絞らない: 実行量はどの値でも (そのまま渡すだけ)
    #[flux_rs::spec(fn<X>(&mut Self, &RunPermit, &mut X, &mut Cpu, u64) -> Result<(Ran, Option<MemFault>), End>)]
    pub(crate) fn run<X: Executor<Region = R>>(&mut self, permit: &RunPermit, executor: &mut X, cpu: &mut Cpu, budget: u64) -> Result<(Ran, Option<MemFault>), End> {
        let base = X::blocks(&self.region);
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region).with_blocks(base).in_run(permit);
        let ran = executor.run(cpu, &mut memory, None, budget);
        sound(&memory)?;
        let fault = memory.fault();
        ran.map(|ran| (ran, fault)).map_err(|broken| End::Broken(Broken::Executor(broken)))
    }

    /// `from` を含むか、その上の、内容を置いてある最初の所 (先頭と、含まない終わり)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 内容を置いてある最初の所。無ければ `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Result<Option<(u64, u64)>, End>)]
    fn placed_from(&self, from: u64) -> Result<Option<(u64, u64)>, End> {
        let found = self.kernel.next_mapping(self.process, GuestAddr::new(from))?;
        Ok(found.map(|mapping| (mapping.range().start().get(), mapping.range().last().get().saturating_add(1))))
    }

    /// 空いている `start` から `end` までに、`contents` で始まり残りが 0 のページを置く。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空いていて、`contents` は範囲より長くない @caller
    /// - 拒む: kome の失敗なら `Err(End)`、資源の上限なら `Ok(Err(資源))`
    /// - 後: 範囲は権限 `prot` で、内容は `contents` の後に 0 が続く @test(run_native_guests_like_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で止まる (放した実体は kome が回収を知らせる)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, Prot, &[u8]) -> Result<Result<(), Resource>, End>)]
    pub(crate) fn place(&mut self, start: u64, end: u64, prot: Prot, contents: &[u8]) -> Result<Result<(), Resource>, End> {
        let range = range(start, end)?;
        let len = end.wrapping_sub(start);
        let backing = match limited(self.kernel.create_backing(self.process, len))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.backings.insert(&mut self.region, backing, len).is_err() {
            self.kernel.release_backing(self.process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        // 書けるうちに内容を入れてから、求められた権限にする。
        let first = if contents.is_empty() { prot } else { Prot::READ_WRITE };
        let mapped = limited(self.backings.map(&mut self.kernel, self.process, range, MapSource::Backing { backing, offset: BackingOffset::new(0) }, first))?;
        self.kernel.release_backing(self.process, backing)?;
        if let Err(resource) = mapped {
            return Ok(Err(resource));
        }
        if !contents.is_empty() {
            let at = u32::try_from(start).map(Va::new).map_err(|_| state("32 ビットに収まらない番地"))?;
            if !self.write(at, contents)? {
                return Err(state("置いたばかりのページへ書けない"));
            }
            self.backings.protect(&mut self.kernel, self.process, range, prot)?;
        }
        Ok(Ok(()))
    }

    /// `start` から `end` までの対応を外す。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(End)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲には何も対応していない
    /// - 変える: self
    /// - 失敗: 変えうる self — kome が拒めば何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<Result<(), Resource>, End>)]
    pub(crate) fn unmap(&mut self, start: u64, end: u64) -> Result<Result<(), Resource>, End> {
        let range = range(start, end)?;
        Ok(limited(self.backings.unmap(&mut self.kernel, self.process, range))?.map(|_| ()))
    }

    /// `start` から `end` までの、内容を置いてある所の権限を `prot` にする。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(End)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲の、内容を置いてある所の権限は `prot` で、内容は変わらない @test(run_native_guests_like_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を変えた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, Prot) -> Result<Result<(), Resource>, End>)]
    pub(crate) fn protect(&mut self, start: u64, end: u64, prot: Prot) -> Result<Result<(), Resource>, End> {
        let mut from = start;
        while let Some((first, last)) = self.placed_from(from)?.filter(|(first, _)| *first < end) {
            let range = range(first.max(start), last.min(end))?;
            if let Err(resource) = limited(self.backings.protect(&mut self.kernel, self.process, range, prot))? {
                return Ok(Err(resource));
            }
            from = last;
        }
        Ok(Ok(()))
    }

    /// `low` から `high` までの、`at` の周りの内容を置いていない所に、権限 `prot` の 0 のページを置く。
    ///
    /// # 契約
    /// - 前: `at` は範囲の中で、範囲はページの境 @caller
    /// - 拒む: 既に内容を置いてあれば内部の状態の誤り、資源の上限なら `End::Limit`、kome の失敗なら `End`
    /// - 後: `at` の上下の、置いてある所か範囲の端までが、権限 `prot` の 0 のページ @test(run_native_guests_like_linux)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64, Prot) -> Result<(), End>)]
    pub(crate) fn populate(&mut self, at: u64, low: u64, high: u64, prot: Prot) -> Result<(), End> {
        let (mut start, mut end, mut from) = (low, high, low);
        while let Some((first, last)) = self.placed_from(from)?.filter(|(first, _)| *first < end) {
            if at < first {
                end = first;
            } else {
                start = last;
                from = last;
            }
        }
        if at < start {
            return Err(state("置いてあるページへのアクセスが、無いと言われた"));
        }
        self.place(start, end, prot, &[])?.map_err(End::Limit)
    }

    /// kome が実体を回収した。内容を放す。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体なら内部の状態の誤り
    /// - 後: 実体の内容を放した
    /// - 変える: self.backings
    /// - 失敗: 変えうる self.backings — 台帳が拒めば変わらない
    pub(crate) fn reclaimed(&mut self, backing: kome::BackingId) -> Result<(), End> {
        match self.backings.remove(backing) {
            Ok(Reclaimed::Freed | Reclaimed::Unplaced) => Ok(()),
            Err(sake::mem::UnknownBacking) => Err(state("台帳に無い実体が回収された")),
        }
    }

    /// プロセスのアドレス空間が無くなった。
    ///
    /// # 契約
    /// - 後: 速い経路の表を捨てた
    /// - 変える: self.backings
    pub(crate) fn exited(&mut self) {
        self.backings.exited(self.process);
    }
}

/// メモリの経路に障害が無いことを確かめる。
///
/// # 契約
/// - 拒む: 経路が壊れていれば `End`
/// - 後: 経路は壊れていない
fn sound(memory: &Memory<'_>) -> Result<(), End> {
    memory.broken().map_or(Ok(()), |broken| Err(End::Broken(Broken::Memory(broken))))
}

/// `at` から `len` バイトのうち、同じページに入る先頭の長さ。
///
/// # 契約
/// - 後: `at` のページの終わりまでと `len` の短い方
///
#[flux_rs::spec(fn(u32, usize[@n]) -> usize{v: v <= n})]
pub(crate) fn within_page(at: u32, len: usize) -> usize {
    host_len(PAGE.saturating_sub(at % PAGE)).min(len)
}

/// 権限 `prot` のページに触れられるか。
///
/// # 契約
/// - 後: 読みか書きか実行ができれば真
pub(crate) const fn is_accessible(prot: Prot) -> bool {
    prot.allows(Access::Read) || prot.allows(Access::Write) || prot.allows(Access::Execute)
}

/// 長さ `len` の、ページの倍数への切り上げ。
///
/// # 契約
/// - 後: `len` 以上で最も小さいページの倍数
///
/// 篩型で絞らない: ビットごとの演算の範囲は Flux が追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> u64)]
pub(crate) const fn page_up(len: u64) -> u64 {
    page_down(len.saturating_add(PAGE_BYTES - 1))
}

/// `at` を含むページの先頭。
///
/// # 契約
/// - 後: `at` 以下で最も大きいページの倍数
///
/// 篩型で絞らない: ビットごとの演算の範囲は Flux が追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> u64)]
pub(crate) const fn page_down(at: u64) -> u64 {
    at & !(PAGE_BYTES - 1)
}

/// ページのバイト数。
pub(crate) const PAGE_BYTES: u64 = Va::new(PAGE).kome().get();
