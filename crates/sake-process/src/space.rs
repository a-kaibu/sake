//! プロセスのアドレス空間と実行: kome の対応づけと、内容の実体をまとめて変え、実行権を借りて命令を実行する。
//! OS ごとの置き方や番号と、CPU の種類は知らない。

use std::ops::Range;
use kome::{AddrWidth, Budget, Effect, ExitCode, GuestAddr, GuestRange, Kernel, PageSize, ProcessId, Start, ThreadFate, ThreadId, WorkerId};
use sake_core::end::Broken;
use sake_mem::guest::PAGE;
use sake_mem::mem::{Backings, Memory, Reclaimed};
use sake_guestmem::region::Region;
use sake_isa::{Addr64, Bus as _};

use crate::abort::{Abort, state};

#[cfg(kani)]
mod proofs;
mod held;
mod pages;
mod fork;
mod shared;
mod pinned;
mod sparse;
pub use self::pages::{Allowed, PAGE_BYTES, granting, is_accessible, page_down, page_up, within_page};
pub use self::shared::Shared;
pub use self::pinned::Pinned;
pub use self::sparse::{Object, Window};

const WORKER: WorkerId = WorkerId::new(0);

/// 一つの実行の、全てのプロセスのアドレス空間。内容は、実行器が作った一つの領域 `R` に置く。
pub struct Spaces<R> {
    kernel: Kernel,
    backings: Backings,
    region: R,
    sparse: sparse::Sparse,
    pins: pinned::Pins,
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
        Ok(Spaces { kernel, backings, region, sparse: sparse::Sparse::default(), pins: pinned::Pins::default() })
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
    pub const fn peak_bytes(&self) -> u64 {
        self.backings.peak_bytes()
    }

    /// 今置いている内容の、全てのプロセスを合わせたバイト数。
    ///
    /// # 契約
    /// - 後: 分け合う内容は一度だけ数える @test(filling_places_only_the_holes)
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
    /// - 失敗: 変えうる out, self.all.backings, self.all.region — 読む途中で経路が壊れる @test(a_space_follows_a_page_map)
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
    /// - 失敗: 変えうる self.all.backings, self.all.region — 書く途中で経路が壊れる @test(a_space_follows_a_page_map)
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
    /// - 失敗: 変えうる self — 実行した後で止まる @test(a_broken_run_stops_the_process)
    /// - 順序: `run` が CPU の状態を書き終えてから実行権を返す @test(a_thread_waits_until_it_is_resumed)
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
    /// - 失敗: 変えうる self — 終わらせた後で漏れが分かる @test(a_broken_run_stops_the_process)
    /// - 順序: 知らせを全て受け取ってから数える @test(a_space_follows_a_page_map)
    pub fn finish(&mut self) -> Result<(), Abort> {
        self.all.kernel.exit_process(self.process, ExitCode::new(0))?;
        if self.all.drain(self.process)? && self.all.is_clean() { Ok(()) } else { Err(Abort::Broken(Broken::Leak)) }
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
