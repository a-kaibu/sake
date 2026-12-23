//! 一つのプロセスのアドレス空間と実行: kome の対応づけと、内容の実体をまとめて変え、実行権を借りて命令を実行する。
//! OS ごとの置き方や番号と、CPU の種類は知らない。

use kome::{Access, AddrWidth, BackingOffset, Budget, Effect, ExitCode, GuestAddr, GuestRange, Kernel, MapSource, MemFault, PageSize, ProcessId, Prot, Resource, Start, ThreadFate, ThreadId, WorkerId};
use sake::end::Broken;
use sake::guest::{PAGE, Va};
use sake::mem::{Backings, Memory, Reclaimed};
use sake_guestmem::region::Region;
use sake_isa::{Addr64, Bus as _};

use crate::abort::{Abort, limited, state};

const WORKER: WorkerId = WorkerId::new(0);

/// 一つのプロセスのアドレス空間。実行器が作った領域 `R` に内容を置く。
pub struct Space<R> {
    kernel: Kernel,
    process: ProcessId,
    backings: Backings,
    region: R,
}

/// 命令の実行が止まった訳の、kome から見た種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// 決めた数の命令を実行した。
    Budget,
    /// メモリのアクセスが失敗した。
    Fault,
    /// OS か CPU の処理が要る (システムコール、例外、扱わない命令)。
    Trap,
}

/// 命令を実行した一回分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ran<E> {
    /// 実行器の止まった理由。
    pub exit: E,
    /// 止まった理由の種類。
    pub why: Why,
    /// 実行した命令の数。
    pub steps: u64,
}

/// `start` から `end` (含まない) までの範囲。
///
/// # 契約
/// - 拒む: 空なら内部の状態の誤り
/// - 後: `start` から `end` の前までの範囲
///
/// 篩型で絞らない: 番地はどの値でも (空なら断る)
#[flux_rs::spec(fn(u64, u64) -> Result<GuestRange, Abort>)]
fn range(start: u64, end: u64) -> Result<GuestRange, Abort> {
    end.checked_sub(start).and_then(|len| GuestRange::new(GuestAddr::new(start), len)).ok_or(state("空の範囲"))
}

impl<R: Region> Space<R> {
    /// 番地の幅が `width` の、空のアドレス空間を持つプロセスを `kernel` に作る。
    ///
    /// # 契約
    /// - 拒む: プロセスか実体の表を作れなければ `Abort`
    /// - 後: 何も対応していないアドレス空間 @test(a_space_follows_a_page_map)
    pub fn new(mut kernel: Kernel, width: AddrWidth, region: R) -> Result<Space<R>, Abort> {
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let capacity = kernel.limits().backing_bytes();
        let backings = Backings::new(&mut kernel, capacity)?;
        let (process, _) = kernel.create_process(width, page)?;
        Ok(Space { kernel, process, backings, region })
    }

    /// 同時に置いていた内容のバイト数の最大。
    ///
    /// # 契約
    /// - 後: 同時に置いていたバイト数の最大 @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u64)]
    pub const fn peak_bytes(&self) -> u64 {
        self.backings.peak_bytes()
    }

    /// 全ての内容を放したか。
    ///
    /// # 契約
    /// - 後: 内容の台帳が空なら真
    const fn is_released(&self) -> bool {
        self.backings.is_empty()
    }

    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `Abort`
    /// - 後: 全て読めれば真 @test(a_space_follows_a_page_map)
    /// - 変える: out, self.backings, self.region
    /// - 失敗: 変えうる out, self.backings, self.region — 読む途中で経路が壊れる @test(a_space_follows_a_page_map)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<bool, Abort>)]
    pub fn read(&mut self, at: u64, out: &mut [u8]) -> Result<bool, Abort> {
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region);
        let read = reached(memory.load(Addr64::new(at), out));
        sound(&memory).map(|()| read)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `Abort`
    /// - 後: 全て書ければ真 @test(a_space_follows_a_page_map)
    /// - 変える: self.backings, self.region
    /// - 失敗: 変えうる self.backings, self.region — 書く途中で経路が壊れる @test(a_space_follows_a_page_map)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<bool, Abort>)]
    pub fn write(&mut self, at: u64, data: &[u8]) -> Result<bool, Abort> {
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region);
        let written = reached(memory.store(Addr64::new(at), data));
        sound(&memory).map(|()| written)
    }

    /// 実行待ちのスレッドを作る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 実行待ちのスレッド @test(a_space_follows_a_page_map) @test(a_thread_waits_until_it_is_resumed)
    /// - 変える: self.kernel
    /// - 失敗: 何も変えない @test(a_broken_run_stops_the_process)
    pub fn thread(&mut self) -> Result<ThreadId, Abort> {
        let (thread, _) = self.kernel.create_thread(self.process, Start::Ready)?;
        Ok(thread)
    }

    /// kome の知らせを処理し、実行権を一度借りて、`left` 個までの命令を `run` に実行させ、実行権を返す。`run` には、このプロセスの
    /// メモリと、実行してよい命令の数を渡す。`blocks` は、領域の先頭の、翻訳したブロックの記憶の中の番地 (無ければ `None`)。
    ///
    /// # 契約
    /// - 前: 実行待ちのスレッドがある @caller
    /// - 拒む: 実行器かメモリの経路の障害、kome の失敗、メモリで止まったのに理由が無ければ `Abort`
    /// - 後: `run` の答えと、最後に失敗したアクセスの理由。命令の数を使い切ったスレッドは実行待ち、他は処理を待っている @test(a_thread_waits_until_it_is_resumed) @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実行した後で止まる @test(a_broken_run_stops_the_process)
    /// - 順序: `run` が CPU の状態を書き終えてから実行権を返す @test(a_thread_waits_until_it_is_resumed)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (小さい方を渡すだけ)
    #[flux_rs::spec(fn<E, B, F>(&mut Self, u64, B, F) -> Result<(Ran<E>, Option<MemFault>), Abort>)]
    pub fn turn<E, B: FnOnce(&R) -> Option<u32>, F: FnOnce(&mut Memory<'_>, u64) -> Result<Ran<E>, Broken>>(&mut self, left: u64, blocks: B, run: F) -> Result<(Ran<E>, Option<MemFault>), Abort> {
        self.drain()?;
        let permit = self.kernel.grant(WORKER)?.ok_or(state("実行待ちのスレッドが無い"))?;
        let whole = permit.budget().get();
        let base = blocks(&self.region);
        let mut memory = Memory::new(&self.kernel, self.process, &mut self.backings, &mut self.region).with_blocks(base).in_run(&permit);
        let ran = run(&mut memory, whole.min(left));
        sound(&memory)?;
        let fault = memory.fault();
        let ran = ran.map_err(Abort::Broken)?;
        let stop = match ran.why {
            Why::Budget if ran.steps >= whole => kome::Stop::BudgetExhausted,
            Why::Budget => kome::Stop::Yielded,
            Why::Fault => kome::Stop::Fault(fault.ok_or(state("メモリの失敗の理由が無い"))?),
            Why::Trap => kome::Stop::Trap,
        };
        let fate = self.kernel.relinquish(permit, stop, Budget::new(ran.steps)).map_err(|refused| Abort::from(refused.error()))?;
        match (fate, ran.why) {
            (ThreadFate::Ready, Why::Budget) | (ThreadFate::Servicing, _) => Ok((ran, fault)),
            (ThreadFate::Ready | ThreadFate::Exited(_), _) => Err(state("実行権を返したスレッドの行き先")),
        }
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome が拒めば `Abort`
    /// - 後: スレッドは実行待ち @test(a_thread_waits_until_it_is_resumed)
    /// - 変える: self.kernel
    /// - 失敗: 何も変えない @test(a_thread_waits_until_it_is_resumed)
    pub fn resume(&mut self, thread: ThreadId) -> Result<(), Abort> {
        self.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// kome の知らせを全て処理する。プロセスが回収されたかを返す。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体の回収か、出していない要求の知らせなら内部の状態の誤り
    /// - 後: 知らせは残っていない。プロセスが回収されていれば真
    /// - 変える: self
    /// - 失敗: 変えうる self — 知らせを受け取った後で止まる
    fn drain(&mut self) -> Result<bool, Abort> {
        let mut gone = false;
        while let Some(effect) = self.kernel.poll_effect() {
            match effect {
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } | Effect::ThreadExited { .. } => {}
                Effect::ProcessExited { .. } => self.exited(),
                Effect::ProcessReclaimed { .. } => gone = true,
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
                Effect::WaitDone { .. } | Effect::IoSubmit { .. } | Effect::IoCancel { .. } => return Err(state("出していない待ちか要求の知らせ")),
            }
        }
        Ok(gone)
    }

    /// プロセスを終わらせ、資源が残っていないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 回収されないか、資源が残っていれば内部の障害
    /// - 後: kome の資源と内容の台帳は空 @test(a_space_follows_a_page_map) @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 終わらせた後で漏れが分かる @test(a_broken_run_stops_the_process)
    /// - 順序: 知らせを全て受け取ってから数える @test(a_space_follows_a_page_map)
    pub fn finish(&mut self) -> Result<(), Abort> {
        self.kernel.exit_process(self.process, ExitCode::new(0))?;
        let gone = self.drain()?;
        let census = self.kernel.census();
        let counts = [census.processes(), census.threads(), census.objects(), census.backings(), census.timers(), census.ios()];
        if gone && counts == [0; 6] && self.is_released() { Ok(()) } else { Err(Abort::Broken(Broken::Leak)) }
    }

    /// 空いている `start` から `end` までを、どのアクセスもできない所にする。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空いていて、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、資源の上限なら `Ok(Err(資源))`
    /// - 後: 範囲は塞がっていて、触れれば「許されない」になる @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — kome が拒めば何も変えない @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<Result<(), Resource>, Abort>)]
    pub fn bar(&mut self, start: u64, end: u64) -> Result<Result<(), Resource>, Abort> {
        let range = range(start, end)?;
        Ok(limited(self.backings.map(&mut self.kernel, self.process, range, MapSource::Reserved, Prot::NONE))?.map(|_| ()))
    }

    /// `from` を含むか、その上の、内容を置いてある最初の所 (先頭と、含まない終わり)。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 内容を置いてある最初の所。無ければ `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, u64) -> Result<Option<(u64, u64)>, Abort>)]
    fn placed_from(&self, from: u64) -> Result<Option<(u64, u64)>, Abort> {
        let found = self.kernel.next_mapping(self.process, GuestAddr::new(from))?;
        Ok(found.map(|mapping| (mapping.range().start().get(), mapping.range().last().get().saturating_add(1))))
    }

    /// 空いている `start` から `end` までに、`contents` で始まり残りが 0 のページを置く。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空いていて、`contents` は範囲より長くない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、資源の上限なら `Ok(Err(資源))`
    /// - 後: 範囲は権限 `prot` で、内容は `contents` の後に 0 が続く @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で止まる (放した実体は kome が回収を知らせる) @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, Prot, &[u8]) -> Result<Result<(), Resource>, Abort>)]
    pub fn place(&mut self, start: u64, end: u64, prot: Prot, contents: &[u8]) -> Result<Result<(), Resource>, Abort> {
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
            if !self.write(start, contents)? {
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
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲には何も対応していない @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — kome が拒めば何も変えない @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<Result<(), Resource>, Abort>)]
    pub fn unmap(&mut self, start: u64, end: u64) -> Result<Result<(), Resource>, Abort> {
        let range = range(start, end)?;
        Ok(limited(self.backings.unmap(&mut self.kernel, self.process, range))?.map(|_| ()))
    }

    /// `start` から `end` までの、内容を置いてある所の権限を `prot` にする。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲の、内容を置いてある所の権限は `prot` で、内容は変わらない @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を変えた後で止まる @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, Prot) -> Result<Result<(), Resource>, Abort>)]
    pub fn protect(&mut self, start: u64, end: u64, prot: Prot) -> Result<Result<(), Resource>, Abort> {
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
    /// - 拒む: 既に内容を置いてあれば内部の状態の誤り、資源の上限なら `Abort::Limit`、kome の失敗なら `Abort`
    /// - 後: `at` の上下の、置いてある所か範囲の端までが、権限 `prot` の 0 のページ @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で止まる @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64, Prot) -> Result<(), Abort>)]
    pub fn populate(&mut self, at: u64, low: u64, high: u64, prot: Prot) -> Result<(), Abort> {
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
        self.place(start, end, prot, &[])?.map_err(Abort::Limit)
    }

    /// kome が実体を回収した。内容を放す。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体なら内部の状態の誤り
    /// - 後: 実体の内容を放した
    /// - 変える: self.backings
    /// - 失敗: 変えうる self.backings — 台帳が拒めば変わらない
    fn reclaimed(&mut self, backing: kome::BackingId) -> Result<(), Abort> {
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
    fn exited(&mut self) {
        self.backings.exited(self.process);
    }
}

/// メモリの経路に障害が無いことを確かめる。
///
/// # 契約
/// - 拒む: 経路が壊れていれば `Abort`
/// - 後: 経路は壊れていない
fn sound(memory: &Memory<'_>) -> Result<(), Abort> {
    memory.broken().map_or(Ok(()), |broken| Err(Abort::Broken(Broken::Memory(broken))))
}

/// アクセスできたか。失敗の理由は [`Memory::fault`] が持つ。
///
/// # 契約
/// - 後: 成功なら真
const fn reached(done: Result<(), sake_isa::MemFault<Addr64>>) -> bool {
    done.is_ok()
}

/// `at` から `len` バイトのうち、同じページに入る先頭の長さ。
///
/// # 契約
/// - 後: `at` のページの終わりまでと `len` の短い方 @test(pages_round_as_the_quotient_does)
///
#[flux_rs::spec(fn(u64, usize[@n]) -> usize{v: v <= n})]
#[must_use]
pub fn within_page(at: u64, len: usize) -> usize {
    usize::try_from(PAGE_BYTES.saturating_sub(at % PAGE_BYTES)).map_or(len, |rest| rest.min(len))
}

/// 権限 `prot` のページに触れられるか。
///
/// # 契約
/// - 後: 読みか書きか実行ができれば真 @test(pages_round_as_the_quotient_does)
#[must_use]
pub const fn is_accessible(prot: Prot) -> bool {
    prot.allows(Access::Read) || prot.allows(Access::Write) || prot.allows(Access::Execute)
}

/// 長さ `len` の、ページの倍数への切り上げ。
///
/// # 契約
/// - 後: `len` 以上で最も小さいページの倍数 @test(pages_round_as_the_quotient_does)
///
/// 篩型で絞らない: ビットごとの演算の範囲は Flux が追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> u64)]
#[must_use]
pub const fn page_up(len: u64) -> u64 {
    page_down(len.saturating_add(PAGE_BYTES - 1))
}

/// `at` を含むページの先頭。
///
/// # 契約
/// - 後: `at` 以下で最も大きいページの倍数 @test(pages_round_as_the_quotient_does)
///
/// 篩型で絞らない: ビットごとの演算の範囲は Flux が追えない (docs/flux.md)
#[flux_rs::spec(fn(u64) -> u64)]
#[must_use]
pub const fn page_down(at: u64) -> u64 {
    at & !(PAGE_BYTES - 1)
}

/// ページのバイト数。
pub const PAGE_BYTES: u64 = Va::new(PAGE).kome().get();
