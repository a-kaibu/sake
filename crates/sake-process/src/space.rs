//! プロセスのアドレス空間と実行: kome の対応づけと、内容の実体をまとめて変え、実行権を借りて命令を実行する。
//! OS ごとの置き方や番号と、CPU の種類は知らない。

use std::ops::Range;
use kome::{Access, AddrWidth, Budget, Effect, ExitCode, GuestAddr, GuestRange, Kernel, PageSize, ProcessId, Prot, Resource, Start, ThreadFate, ThreadId, WorkerId};
use sake_core::end::Broken;
use sake_mem::guest::{PAGE, Va};
use sake_mem::mem::{Backings, Memory, Reclaimed};
use sake_guestmem::region::Region;
use sake_isa::{Addr64, Bus as _};

use sake_num::{Absent, Clamped as _, OrAbsent as _};
use crate::abort::{Abort, limited, state};

#[cfg(kani)]
mod proofs;
mod fork;
mod shared;
pub use self::shared::Shared;

const WORKER: WorkerId = WorkerId::new(0);

/// 一つの実行の、全てのプロセスのアドレス空間。内容は、実行器が作った一つの領域 `R` に置く。
pub struct Spaces<R> {
    kernel: Kernel,
    backings: Backings,
    region: R,
}

/// [`Spaces`] の中の、一つのプロセスのアドレス空間。
pub struct Space<'a, R> {
    all: &'a mut Spaces<R>,
    process: ProcessId,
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

/// kome の言葉の範囲 `range`。
fn guest_range(range: &Range<u64>) -> Result<GuestRange, Abort> {
    range.end.checked_sub(range.start).and_then(|len| GuestRange::new(GuestAddr::new(range.start), len)).ok_or(state("空の範囲"))
}

impl<R: Region> Spaces<R> {
    /// `kernel` に作るプロセスの内容を `region` に置く、まだプロセスの無い実行。
    ///
    /// # 契約
    /// - 拒む: 実体の表を作れなければ `Abort`
    /// - 後: プロセスも内容も無い @test(spaces_do_not_see_each_other)
    pub fn new(mut kernel: Kernel, region: R) -> Result<Spaces<R>, Abort> {
        let capacity = kernel.limits().backing_bytes();
        let backings = Backings::new(&mut kernel, capacity)?;
        Ok(Spaces { kernel, backings, region })
    }

    /// プロセスが一つの実行。番地の幅は `width`。
    ///
    /// # 契約
    /// - 拒む: 実行やプロセスを作れなければ `Abort`
    /// - 後: 空のアドレス空間を持つプロセスが一つ @test(a_space_follows_a_page_map)
    pub fn alone(kernel: Kernel, region: R, width: AddrWidth) -> Result<(Spaces<R>, ProcessId), Abort> {
        let mut spaces = Spaces::new(kernel, region)?;
        let process = spaces.create(width)?;
        Ok((spaces, process))
    }

    /// 番地の幅が `width` の、空のアドレス空間を持つプロセスを作る。
    ///
    /// # 契約
    /// - 拒む: プロセスを作れなければ `Abort`
    /// - 後: 何も対応していないアドレス空間 @test(a_space_follows_a_page_map)
    pub fn create(&mut self, width: AddrWidth) -> Result<ProcessId, Abort> {
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = self.kernel.create_process(width, page)?;
        Ok(process)
    }

    /// プロセス `process` のアドレス空間。
    pub const fn of(&mut self, process: ProcessId) -> Space<'_, R> {
        Space { all: self, process }
    }

    /// 同時に置いていた内容のバイト数の、全てのプロセスを合わせた最大。
    ///
    /// # 契約
    /// - 後: 同時に置いていたバイト数の最大 @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub const fn peak_bytes(&self) -> u64 {
        self.backings.peak_bytes()
    }

    /// 今置いている内容の、全てのプロセスを合わせたバイト数。
    ///
    /// # 契約
    /// - 後: 分け合う内容は一度だけ数える @test(filling_places_only_the_holes)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub const fn held_bytes(&self) -> u64 {
        self.backings.total_bytes()
    }

    /// kome の知らせを全て処理する。`process` が回収されたかを返す。
    fn drain(&mut self, process: ProcessId) -> Result<bool, Abort> {
        let mut gone = false;
        while let Some(effect) = self.kernel.poll_effect() {
            match effect {
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } | Effect::ThreadExited { .. } => {}
                Effect::ProcessExited { process, .. } => self.backings.exited(process),
                Effect::ProcessReclaimed { process: reclaimed, .. } => gone |= reclaimed == process,
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
                Effect::WaitDone { .. } | Effect::IoSubmit { .. } | Effect::IoCancel { .. } => return Err(state("出していない待ちか要求の知らせ")),
            }
        }
        Ok(gone)
    }

    /// kome が実体を回収した。内容を放す。
    fn reclaimed(&mut self, backing: kome::BackingId) -> Result<(), Abort> {
        match self.backings.remove(backing) {
            Ok(Reclaimed::Freed | Reclaimed::Unplaced) => Ok(()),
            Err(sake_mem::mem::UnknownBacking) => Err(state("台帳に無い実体が回収された")),
        }
    }

    /// 最後のプロセスが終わった後なら、資源が残っていないか。
    fn is_clean(&self) -> bool {
        let census = self.kernel.census();
        census.processes() != 0 || ([census.threads(), census.objects(), census.backings(), census.timers(), census.ios()] == [0; 5] && self.backings.is_empty())
    }
}

impl<R> Space<'_, R> {
    /// 同じアドレス空間を、短い間だけ貸す。
    pub const fn again(&mut self) -> Space<'_, R> {
        Space { all: self.all, process: self.process }
    }
}

impl<R: Region> Space<'_, R> {
    /// ゲストの `at` から `out` の長さだけ読む。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `Abort`
    /// - 後: 全て読めれば真 @test(a_space_follows_a_page_map)
    /// - 変える: out, self.all.backings, self.all.region
    /// - 失敗: 変えうる out, self.all.backings, self.all.region — 読む途中で経路が壊れる @test(a_space_follows_a_page_map)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &mut [u8]) -> Result<bool, Abort>)]
    pub fn read(&mut self, at: u64, out: &mut [u8]) -> Result<bool, Abort> {
        let mut memory = Memory::new(&self.all.kernel, self.process, &mut self.all.backings, &mut self.all.region);
        let read = reached(memory.load(Addr64::new(at), out));
        sound(&memory).map(|()| read)
    }

    /// ゲストの `at` から `data` を書く。触れられない番地があれば偽。
    ///
    /// # 契約
    /// - 拒む: メモリの経路の障害なら `Abort`
    /// - 後: 全て書ければ真 @test(a_space_follows_a_page_map)
    /// - 変える: self.all.backings, self.all.region
    /// - 失敗: 変えうる self.all.backings, self.all.region — 書く途中で経路が壊れる @test(a_space_follows_a_page_map)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> Result<bool, Abort>)]
    pub fn write(&mut self, at: u64, data: &[u8]) -> Result<bool, Abort> {
        let mut memory = Memory::new(&self.all.kernel, self.process, &mut self.all.backings, &mut self.all.region);
        let written = reached(memory.store(Addr64::new(at), data));
        sound(&memory).map(|()| written)
    }

    /// 実行待ちのスレッドを作る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗と資源の上限なら `Abort`
    /// - 後: 実行待ちのスレッド @test(a_space_follows_a_page_map) @test(a_thread_waits_until_it_is_resumed)
    /// - 変える: self.all.kernel
    /// - 失敗: 何も変えない @test(a_broken_run_stops_the_process)
    pub fn thread(&mut self) -> Result<ThreadId, Abort> {
        let (thread, _) = self.all.kernel.create_thread(self.process, Start::Ready)?;
        Ok(thread)
    }

    /// kome の知らせを処理し、このプロセスのスレッド `thread` の実行権を一度借りて、`left` 個までの命令を `run` に実行させ、実行権を返す。`run` には、このプロセスの
    /// メモリと、実行してよい命令の数を渡す。`blocks` は、領域の先頭の、翻訳したブロックの記憶の中の番地 (無ければ `None`)。
    ///
    /// # 契約
    /// - 拒む: `thread` が実行待ちでないか、他のプロセスのものか、実行器かメモリの経路の障害、kome の失敗、メモリで止まったのに理由が無ければ `Abort`
    /// - 後: `run` の答え。命令の数を使い切ったスレッドは実行待ち、他は処理を待っている @test(a_thread_waits_until_it_is_resumed) @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実行した後で止まる @test(a_broken_run_stops_the_process)
    /// - 順序: `run` が CPU の状態を書き終えてから実行権を返す @test(a_thread_waits_until_it_is_resumed)
    ///
    /// 篩型で絞らない: 実行量はどの値でも (小さい方を渡すだけ)
    #[flux_rs::spec(fn<E, B, F>(&mut Self, ThreadId, u64, B, F) -> Result<Ran<E>, Abort>)]
    pub fn turn<E, B: FnOnce(&R) -> Option<u32>, F: FnOnce(&mut Memory<'_>, u64) -> Result<Ran<E>, Broken>>(&mut self, thread: ThreadId, left: u64, blocks: B, run: F) -> Result<Ran<E>, Abort> {
        self.all.drain(self.process)?;
        let permit = self.all.kernel.grant_thread(WORKER, thread)?;
        if permit.process() != self.process {
            self.all.kernel.relinquish(permit, kome::Stop::Yielded, Budget::new(0)).map_err(|refused| Abort::from(refused.error()))?;
            return Err(state("他のプロセスのスレッド"));
        }
        let whole = permit.budget().get();
        let base = blocks(&self.all.region);
        let mut memory = Memory::new(&self.all.kernel, self.process, &mut self.all.backings, &mut self.all.region).with_blocks(base).in_run(&permit);
        let ran = run(&mut memory, whole.min(left));
        sound(&memory)?;
        let ran = ran.map_err(Abort::Broken)?;
        let stop = match ran.why {
            Why::Budget if ran.steps >= whole => kome::Stop::BudgetExhausted,
            Why::Budget => kome::Stop::Yielded,
            Why::Fault => kome::Stop::Fault(memory.fault().ok_or(state("メモリの失敗の理由が無い"))?),
            Why::Trap => kome::Stop::Trap,
        };
        let fate = self.all.kernel.relinquish(permit, stop, Budget::new(ran.steps)).map_err(|refused| Abort::from(refused.error()))?;
        match (fate, ran.why) {
            (ThreadFate::Ready, Why::Budget) | (ThreadFate::Servicing, _) => Ok(ran),
            (ThreadFate::Ready | ThreadFate::Exited(_), _) => Err(state("実行権を返したスレッドの行き先")),
        }
    }

    /// 処理を終えたスレッドを実行待ちへ戻す。
    ///
    /// # 契約
    /// - 拒む: kome が拒めば `Abort`
    /// - 後: スレッドは実行待ち @test(a_thread_waits_until_it_is_resumed)
    /// - 変える: self.all.kernel
    /// - 失敗: 何も変えない @test(a_thread_waits_until_it_is_resumed)
    pub fn resume(&mut self, thread: ThreadId) -> Result<(), Abort> {
        self.all.kernel.continue_thread(thread)?;
        Ok(())
    }

    /// このプロセスの他のスレッドを残して、スレッド `thread` を終わらせる。
    ///
    /// # 契約
    /// - 前: このプロセスのスレッドが他に残る @caller
    /// - 拒む: kome が拒むか、プロセスが回収されれば `Abort`
    /// - 後: スレッドは無く、アドレス空間はそのまま @test(a_thread_ends_without_ending_the_space)
    /// - 変える: self
    /// - 失敗: 変えうる self — 終わらせた後で知らせの処理に失敗する
    pub fn end_thread(&mut self, thread: ThreadId) -> Result<(), Abort> {
        self.all.kernel.terminate_thread(thread, ExitCode::new(0))?;
        if self.all.drain(self.process)? { Err(state("最後のスレッドを終わらせた")) } else { Ok(()) }
    }

    /// プロセスを終わらせ、資源が残っていないことを確かめる。
    ///
    /// # 契約
    /// - 拒む: 回収されないか、資源が残っていれば内部の障害
    /// - 後: プロセスは無い。他のプロセスも無ければ、kome の資源と内容の台帳は空 @test(spaces_do_not_see_each_other) @test(a_space_follows_a_page_map) @test(every_file_ends_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 終わらせた後で漏れが分かる @test(a_broken_run_stops_the_process)
    /// - 順序: 知らせを全て受け取ってから数える @test(a_space_follows_a_page_map)
    pub fn finish(&mut self) -> Result<(), Abort> {
        self.all.kernel.exit_process(self.process, ExitCode::new(0))?;
        if self.all.drain(self.process)? && self.all.is_clean() { Ok(()) } else { Err(Abort::Broken(Broken::Leak)) }
    }

    /// 内容を置いてあるバイト数。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 置いてある所の長さの和 @test(filling_places_only_the_holes)
    pub fn resident(&self) -> Result<u64, Abort> {
        self.resident_between(&(0..u64::MAX))
    }

    /// `range` の、内容を置いてある所の長さの和。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 範囲の中の置いてある長さの和 @test(filling_places_only_the_holes)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    pub fn resident_between(&self, range: &Range<u64>) -> Result<u64, Abort> {
        let mut total = 0_u64;
        for placed in self.placed_between(range)? {
            total = total.saturating_add(placed.end.saturating_sub(placed.start));
        }
        Ok(total)
    }

    /// `range` の中で、内容を置いてある所を、番地の順に。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `Abort`
    /// - 後: 範囲で切った、置いてある所 @test(filling_places_only_the_holes)
    ///
    /// 篩型で絞らない: 番地はどの値でも
    pub fn placed_between(&self, &Range { start, end }: &Range<u64>) -> Result<Vec<Range<u64>>, Abort> {
        let (mut from, mut found) = (start, Vec::new());
        while let Some((first, last)) = self.placed_from(from)? {
            // 範囲が空なら、それを含む所があっても何も無い。
            let first = first.max(start);
            if first >= end {
                break;
            }
            found.push(first..last.min(end));
            if last <= from {
                break;
            }
            from = last;
        }
        Ok(found)
    }

    /// `from` を含むか、その上の、内容を置いてある最初の所 (先頭と、含まない終わり)。
    fn placed_from(&self, from: u64) -> Result<Option<(u64, u64)>, Abort> {
        let found = self.all.kernel.next_mapping(self.process, GuestAddr::new(from))?;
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
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot, &[u8]) -> Result<Result<(), Resource>, Abort>)]
    pub fn place(&mut self, range: &Range<u64>, prot: Prot, contents: &[u8]) -> Result<Result<(), Resource>, Abort> {
        // (空の範囲は、内容を作る前に断る)
        guest_range(range)?;
        let shared = match self.share(range.end.wrapping_sub(range.start))? {
            Ok(shared) => shared,
            Err(resource) => return Ok(Err(resource)),
        };
        self.write_shared(&shared, 0, contents)?;
        let placed = self.place_shared(range, prot, &shared, 0)?;
        self.release(shared)?;
        Ok(placed)
    }

    /// `range` の対応を外す。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲には何も対応していない @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — kome が拒めば何も変えない @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>) -> Result<Result<(), Resource>, Abort>)]
    pub fn unmap(&mut self, range: &Range<u64>) -> Result<Result<(), Resource>, Abort> {
        let range = guest_range(range)?;
        Ok(limited(self.all.backings.unmap(&mut self.all.kernel, self.process, range))?.map(|_| ()))
    }

    /// `range` の、内容を置いてある所の権限を `prot` にする。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: kome の失敗なら `Err(Abort)`、分けて資源の上限を超えるなら `Ok(Err(資源))`
    /// - 後: 範囲の、内容を置いてある所の権限は `prot` で、内容は変わらない @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を変えた後で止まる @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot) -> Result<Result<(), Resource>, Abort>)]
    pub fn protect(&mut self, &Range { start, end }: &Range<u64>, prot: Prot) -> Result<Result<(), Resource>, Abort> {
        let mut from = start;
        while let Some((first, last)) = self.placed_from(from)?.filter(|(first, _)| *first < end) {
            let range = guest_range(&(first.max(start)..last.min(end)))?;
            if let Err(resource) = limited(self.all.backings.protect(&mut self.all.kernel, self.process, range, prot))? {
                return Ok(Err(resource));
            }
            from = last;
        }
        Ok(Ok(()))
    }

    /// `window` の中の、`at` の周りの内容を置いていない所に、権限 `prot` の 0 のページを置く。
    ///
    /// # 契約
    /// - 前: `at` は範囲の中で、範囲はページの境 @caller
    /// - 拒む: 既に内容を置いてあれば内部の状態の誤り、資源の上限なら `Abort::Limit`、kome の失敗なら `Abort`
    /// - 後: `at` の上下の、置いてある所か範囲の端までが、権限 `prot` の 0 のページ @test(a_space_follows_a_page_map)
    /// - 変える: self
    /// - 失敗: 変えうる self — 実体を作った後で止まる @test(a_space_out_of_resources_still_ends_clean)
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, u64, &Range<u64>, Prot) -> Result<(), Abort>)]
    pub fn populate(&mut self, at: u64, window: &Range<u64>, prot: Prot) -> Result<(), Abort> {
        let (mut start, mut end, mut from) = (window.start, window.end, window.start);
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
        self.place(&(start..end), prot, &[])?.map_err(Abort::Limit)
    }

    /// `range` の、まだ内容を置いていない所に、権限 `prot` の 0 のページを置く。
    ///
    /// # 契約
    /// - 前: 範囲はページの境で、空でない @caller
    /// - 拒む: 資源の上限なら `Abort::Limit`、kome の失敗なら `Abort`
    /// - 後: 範囲の全てに内容があり、置いてあった内容は変わらない @test(filling_places_only_the_holes)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の部分を置いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (kome が範囲を確かめる)
    #[flux_rs::spec(fn(&mut Self, &Range<u64>, Prot) -> Result<(), Abort>)]
    pub fn fill(&mut self, &Range { start, end }: &Range<u64>, prot: Prot) -> Result<(), Abort> {
        let mut from = start;
        while from < end {
            let (first, last) = self.placed_from(from)?.map(|(first, last)| (first.min(end), last)).absent(Absent::NotFound, (end, end));
            if from < first {
                self.place(&(from..first), prot, &[])?.map_err(Abort::Limit)?;
            }
            from = last.max(first);
        }
        Ok(())
    }
}

/// メモリの経路に障害が無いことを確かめる。
const fn sound(memory: &Memory<'_>) -> Result<(), Abort> {
    match memory.broken() {
        Some(broken) => Err(Abort::Broken(Broken::Memory(broken))),
        None => Ok(()),
    }
}

/// アクセスできたか。失敗の理由は [`Memory::fault`] が持つ。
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
    usize::clamped(PAGE_BYTES.saturating_sub(at % PAGE_BYTES)).min(len)
}

/// ページに許すアクセス。
#[derive(Clone, Copy, Debug)]
pub struct Allowed {
    /// 読める。
    pub read: bool,
    /// 書ける。
    pub write: bool,
    /// 実行できる。
    pub execute: bool,
}

/// 許すアクセスの権限。どの CPU のページも、書けるか実行できれば読める。
///
/// # 契約
/// - 後: 書けるのと実行できるのは引数の通りで、読めるのはどれかを許すとき @kani(process_page_protection)
#[must_use]
pub const fn granting(Allowed { read, write, execute }: Allowed) -> Prot {
    Prot::NONE.with_if(Access::Read, read || write || execute).with_if(Access::Write, write).with_if(Access::Execute, execute)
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
#[must_use]
pub const fn page_down(at: u64) -> u64 {
    at & !(PAGE_BYTES - 1)
}

/// ページのバイト数。
pub const PAGE_BYTES: u64 = Va::new(PAGE).kome().get();
