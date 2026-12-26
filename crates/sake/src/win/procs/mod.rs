//! 複数のプロセス: 動いているプロセスの状態と、休んでいるプロセスの状態の入れ替え。
//!
//! [`Windows`] の欄のうち、プロセスごとのもの (核と、[`dlls::Own`] の DLL の状態) は、いま扱っているプロセスの分だけが欄にあり、他のプロセスの分は [`Parked`] にしまう。スレッドの
//! 出来事を扱う前に、そのスレッドのプロセスへ入れ替える ([`Windows::enter_thread`])。
//!
//! システム全体のもの (ウィンドウとメッセージ、GDI、入力文脈、レジストリ、名前つきのカーネルオブジェクトの
//! 名前空間と mutex) は入れ替えない。kernel32 の欄のうち名前空間 (`objects`)・mutex (`mutexes`)・写像 (`mappings`、名前は
//! 名前空間にある)・コンソール (`consoles`)・読み込みの途中の写像 (`section_reads`、同じファイルを他のプロセスが書くか移せば効く) はシステム全体なので、入れ替えた後で戻す ([`Windows::exchange`])。休んでいるプロセスの `Kernel32` の
//! その五つの欄は使わない (空のまま)。

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{Kernel, ProcessId, ProcessPhase, ThreadId};

use super::{Core, Windows, dlls, state, win16, win64};
use crate::end::End;
use super::handles::Object;
use super::kernel32::affinity::Mask;
use super::kernel32::mapping;
use super::kernel32::objects::Shared;
use super::Env;

/// 複数のプロセスの、システム全体の覚え。
#[derive(Debug, Save)]
pub(super) struct Procs {
    /// 最初のプロセス (実行ファイルから始めたもの)。これが回収されると実行が終わる。
    #[save(1)]
    pub(super) root: ProcessId,
    /// 休んでいるプロセスの、プロセスごとの状態。
    #[save(2)]
    pub(super) parked: BTreeMap<ProcessId, Parked>,
    /// 次に作るプロセスのプロセス ID。
    #[save(3)]
    pub(super) next_pid: u32,
    /// 回収された子のプロセス (親のハンドルが問う)。
    #[save(4)]
    pub(super) ended: BTreeMap<ProcessId, Ended>,
    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    #[save(5)]
    busy: u64,
}

/// 回収された子のプロセスの、ハンドルが残る間に答えるもの。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Ended {
    /// 終了コード。
    #[save(1)]
    code: u32,
    /// 終わったときの CPU の割り当て (guest/termproc.golden の child.ended.kept)。
    #[save(2)]
    affinity: Mask,
}

impl Procs {
    /// 最初のプロセスだけの覚え。
    ///
    /// # 契約
    /// - 後: 最初のプロセスが `root`、休んでいるプロセスも回収した子も無く、次のプロセス ID が `next_pid` @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    pub(super) const fn new(root: ProcessId, next_pid: u32) -> Procs {
        Procs { root, parked: BTreeMap::new(), next_pid, ended: BTreeMap::new(), busy: 0 }
    }
}

/// 休んでいるプロセスの、プロセスごとの状態。
#[derive(Debug, Save)]
pub(super) struct Parked {
    #[save(1)]
    pub(super) core: Core,
    /// DLL の状態。
    #[save(2)]
    pub(super) own: dlls::Own,
    #[save(3)]
    pub(super) win16: win16::Win16,
    /// x64 のプログラムの状態。
    #[save(4)]
    pub(super) win64: win64::Win64,
}

impl Parked {
    /// 新しいプロセスの、何も読み込んでいない状態。
    pub(super) fn fresh(core: Core) -> Parked {
        Parked {
            core,
            own: dlls::Own::default(),
            win16: win16::Win16::default(),
            win64: win64::Win64::default(),
        }
    }
}

impl Windows {
    /// 動いているプロセスの状態と `parked` を入れ替える。名前空間と mutex と写像とディレクトリの変化の通知の表と周期のタイマの表は、
    /// 全てのプロセスで一つなので動いている側に残す。
    ///
    /// # 契約
    /// - 後: プロセスごとの欄と `parked` の中身が入れ替わる。kernel32 の名前空間と mutex と写像とコンソールと、変化の通知と周期のタイマの表は元のまま @test(sake::guests chgchild::the_default_host_matches_windows)
    /// - 変える: self, parked
    pub(super) const fn exchange(&mut self, parked: &mut Parked) {
        core::mem::swap(&mut self.core, &mut parked.core);
        core::mem::swap(&mut self.core.watches, &mut parked.core.watches);
        core::mem::swap(&mut self.core.cycles, &mut parked.core.cycles);
        core::mem::swap(&mut self.own, &mut parked.own);
        let (kernel32, rested) = (&mut self.own.kernel32, &mut parked.own.kernel32);
        core::mem::swap(&mut kernel32.objects, &mut rested.objects);
        core::mem::swap(&mut kernel32.mutexes, &mut rested.mutexes);
        core::mem::swap(&mut kernel32.waitables, &mut rested.waitables);
        core::mem::swap(&mut kernel32.mappings, &mut rested.mappings);
        core::mem::swap(&mut kernel32.pipes, &mut rested.pipes);
        core::mem::swap(&mut kernel32.consoles, &mut rested.consoles);
        core::mem::swap(&mut kernel32.section_reads, &mut rested.section_reads);
        core::mem::swap(&mut self.win16, &mut parked.win16);
        core::mem::swap(&mut self.win64, &mut parked.win64);
    }

    /// 休んでいるプロセスの完了ポートへの知らせを届ける。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: 生きているプロセスのポートに積み、待つスレッドを起こす。終わったプロセスの知らせは捨てる @test(sake::guests npchild::the_default_host_matches_windows)
    /// - 変える: self, env
    /// - 失敗: 変えうる self, env — 途中まで届けて止まる
    pub(super) fn deliver_packets(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        for (process, port, packet) in self.own.kernel32.pipes.take_outbox() {
            let Some(parked) = self.procs.parked.get_mut(&process) else { continue };
            if env.kernel.process_phase(process) == Ok(ProcessPhase::Alive) {
                super::kernel32::ports::post_in(&mut parked.own.kernel32, process, env, port, packet)?;
            }
        }
        Ok(())
    }

    /// `process` を動いているプロセスにする。
    pub(crate) fn switch_to(&mut self, process: ProcessId) -> Result<(), End> {
        if self.core.process == process {
            return Ok(());
        }
        let mut parked = self.procs.parked.remove(&process).ok_or(state("休んでいるプロセスが無い"))?;
        self.exchange(&mut parked);
        let previous = parked.core.process;
        self.procs.parked.insert(previous, parked);
        Ok(())
    }

    /// `thread` のプロセスを動いているプロセスにする。
    pub(crate) fn enter_thread(&mut self, kernel: &Kernel, thread: ThreadId) -> Result<(), End> {
        let process = kernel.process_of(thread).map_err(End::from)?;
        self.switch_to(process)
    }

    /// 実行していたスレッド `thread` に CPU の時間 `nanos` (ナノ秒) を付ける。
    ///
    /// # 契約
    /// - 前: 動いているプロセスは `thread` のプロセス @caller
    /// - 拒む: スレッドの状態か記録が無ければ内部の不変条件の違反 (何も変えない)
    /// - 後: スレッドとそのプロセスとシステムの使った時間が `nanos` 増える @test(sake::cputime computing_threads_are_charged_the_cpu_time)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 時間はどの値でも (足し算は端で止まる)
    #[flux_rs::spec(fn(&mut Self, ThreadId, u64) -> Result<(), End>)]
    pub(crate) fn charge(&mut self, thread: ThreadId, nanos: u64) -> Result<(), End> {
        let id = self.core.threads.get(&thread).ok_or(state("時間を付けるスレッドの状態が無い"))?.id;
        self.core.records.charge(id, nanos).ok_or(state("時間を付けるスレッドの記録が無い"))?;
        self.procs.busy = self.procs.busy.saturating_add(nanos);
        Ok(())
    }

    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    ///
    /// # 契約
    /// - 後: [`Windows::charge`] で付けた時間の和 @test(sake::cputime computing_threads_are_charged_the_cpu_time)
    ///
    /// 篩型で絞らない: 時間はどの値でも (覚えた値を返すだけ)
    pub(super) const fn busy_nanos(&self) -> u64 {
        self.procs.busy
    }

    /// 番号 `id` のスレッドが、休んでいる終わっていないプロセスにあるか。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの他の、終わっていないプロセスに番号 `id` のスレッドがあれば真 @test(sake::guests procthr::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    pub(super) fn foreign_thread(&self, id: u32) -> bool {
        self.procs.parked.values().any(|parked| parked.core.exit.is_none() && parked.core.threads.values().any(|thread| thread.id == id))
    }

    /// 進行中の要求 `io` を待つスレッドのプロセスを動いているプロセスにする。どのプロセスも待っていなければ
    /// 何もしない。
    ///
    /// # 契約
    /// - 拒む: [`Windows::switch_to`] の拒むもの
    /// - 後: `io` を待つプロセスがあれば、その状態が欄にある @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(crate) fn enter_io(&mut self, io: kome::IoId) -> Result<(), End> {
        if self.core.transfers.contains_key(&io) {
            return Ok(());
        }
        let mut owner = None;
        for (process, parked) in &self.procs.parked {
            if parked.core.transfers.contains_key(&io) {
                owner = Some(*process);
            }
        }
        match owner {
            Some(process) => self.switch_to(process),
            None => Ok(()),
        }
    }

    /// 最初のプロセス (実行ファイルから始めたもの)。
    ///
    /// # 契約
    /// - 後: 最初のプロセス @test(sake::guests childproc::the_default_host_matches_windows)
    #[must_use]
    pub const fn root(&self) -> ProcessId {
        self.procs.root
    }

    /// 最初のプロセス (実行ファイルから始めたもの) の核。
    pub(crate) fn root_core(&self) -> Option<&Core> {
        if self.core.process == self.procs.root {
            Some(&self.core)
        } else {
            self.procs.parked.get(&self.procs.root).map(|parked| &parked.core)
        }
    }

    /// 全てのプロセスの核 (動いているもの、休んでいるもの)。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの核、続いて休んでいるプロセスの核 @test(sake::guests enumthread::the_default_host_matches_windows)
    pub(crate) fn cores(&self) -> impl Iterator<Item = &Core> {
        core::iter::once(&self.core).chain(self.procs.parked.values().map(|parked| &parked.core))
    }

    /// `process` の核 (動いていても休んでいても)。
    #[must_use]
    pub fn core_of(&self, process: ProcessId) -> Option<&Core> {
        if self.core.process == process {
            Some(&self.core)
        } else {
            self.procs.parked.get(&process).map(|parked| &parked.core)
        }
    }

    /// 回収されたプロセスの状態を捨てる。動いていれば最初のプロセスへ入れ替えてから捨てる。
    ///
    /// # 契約
    /// - 拒む: 最初のプロセスなら内部の不変条件の違反 (何も変えない)
    /// - 後: `process` の状態が無く、終了コードと CPU の割り当てを覚える @test(sake::guests childproc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 最初のプロセスへ入れ替えた後で止まる
    pub(crate) fn forget_process(&mut self, process: ProcessId) -> Result<(), End> {
        if process == self.procs.root {
            return Err(state("最初のプロセスの状態は捨てない"));
        }
        let root = self.procs.root;
        if self.core.process == process {
            self.switch_to(root)?;
        }
        if let Some(parked) = self.procs.parked.remove(&process) {
            self.procs.ended.insert(process, Ended { code: parked.core.exit.ok_or(state("終わったプロセスの終了コードが無い"))?, affinity: parked.core.records.fresh().mask() });
        }
        Ok(())
    }
}

impl Windows {
    /// 終わるプロセスのハンドルのうち、システム全体の名前空間に数えたもの (イベント・セマフォ・mutex・待機可能タイマ・写像) を閉じたと数え、パイプの端を閉じ、写像の見え方を外したと数え、
    /// 見張っていたディレクトリの変化の通知と、動いている周期のタイマを表から消す。保持は kome がプロセスの終わりに放す。
    ///
    /// # 契約
    /// - 拒む: 名前空間に登録の無いハンドルなら内部の不変条件の違反
    /// - 後: 各ハンドルの数を一つずつ減らし、最後のハンドルなら名前を消す (mutex は状態も消す)。写像は、ハンドルも見え方もどのプロセスにも無くなれば表から外して実体の参照を放す (guest/sharemap.golden の kept.*・view.*・orphan.*)。他のプロセスが開いたものは残る。待機可能タイマは他のプロセスで動き続け、終わったスレッドの持っていた mutex は捨てられたものとして他のプロセスの待ちを解く @test(sake::guests timershare::the_default_host_matches_windows)。このプロセスの変化の通知は表に無い @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests chgchild::the_default_host_matches_windows)
    /// - 変える: env, self.core, self.own.kernel32
    /// - 失敗: 変えうる env, self.core, self.own.kernel32 — 途中まで数えて止まる
    pub(super) fn close_shared_at_exit(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        use super::kernel32::objects::Closed;
        self.core.watches.forget(self.core.process);
        for index in 0..self.core.handles.slot_count() {
            let Some(object) = self.core.handles.slot(index) else { continue };
            if let Object::Pipe(end) = object {
                super::kernel32::pipe::close(&mut self.own.kernel32, self.core.process, env, end)?;
            }
            match exit_count(&object) {
                Some(Shared::Mutex(key)) => match self.own.kernel32.objects.closed(Shared::Mutex(key))? {
                    Closed::Open => {}
                    Closed::Last => drop(self.own.kernel32.mutexes.table.remove(&key)),
                },
                Some(Shared::Section(key)) => match self.own.kernel32.objects.closed(Shared::Section(key))? {
                    Closed::Open => {}
                    Closed::Last => {
                        if let Some(unused) = self.own.kernel32.mappings.handles_closed(key)? {
                            mapping::release(env, unused)?;
                        }
                    }
                },
                Some(Shared::Timer(object)) => match self.own.kernel32.objects.closed(Shared::Timer(object))? {
                    Closed::Open => {}
                    Closed::Last => self.own.kernel32.waitables.forget(&mut self.core.cycles, env.kernel, object, Some(self.core.process))?,
                },
                Some(shared @ (Shared::Event(_) | Shared::Semaphore(_))) => drop(self.own.kernel32.objects.closed(shared)?),
                None => {}
            }
        }
        let parked = &self.procs.parked;
        let holder = |shared: Shared| parked.iter().find(|(_, other)| other.core.handles.holds(|object| exit_count(object) == Some(shared))).map(|(process, _)| *process);
        self.own.kernel32.waitables.owner_ended(&mut self.core.cycles, env.kernel, self.core.process, |object| holder(Shared::Timer(object)))?;
        self.own.kernel32.mutexes.owner_ended(env.kernel, |key| holder(Shared::Mutex(key)))?;
        for view in self.own.kernel32.allocations.values().filter_map(|allocation| allocation.mapped_view()) {
            if let Some(unused) = self.own.kernel32.mappings.view_removed(view.section)? {
                mapping::release(env, unused)?;
            }
        }
        Ok(())
    }

    /// `process` の終了コード。動いていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: 状態があればその終了コード (動いていれば `None`)、回収されていれば覚えた終了コード @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 終了コードはどの値でも (覚えた値を返すだけ)
    pub(crate) fn process_exit_code(&self, process: ProcessId) -> Result<Option<u32>, End> {
        match self.core_of(process) {
            Some(core) => Ok(core.exit),
            None => self.procs.ended.get(&process).map(|ended| Some(ended.code)).ok_or(state("終了の記録の無いプロセス")),
        }
    }

    /// `process` を走らせてよい CPU。終わったプロセスは終わったときのもの。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: 最後に [`Windows::confine_process`] で置いたマスク (置いていなければ見せる CPU の全て) @test(sake::guests termproc::the_default_host_matches_windows)
    pub(in crate::win) fn process_affinity(&self, process: ProcessId) -> Result<Mask, End> {
        match self.core_of(process) {
            Some(core) => Ok(core.records.fresh().mask()),
            None => self.procs.ended.get(&process).map(|ended| ended.affinity).ok_or(state("終了の記録の無いプロセス")),
        }
    }

    /// 動いている `process` と、その全てのスレッドを走らせてよい CPU を `mask` にする。
    ///
    /// # 契約
    /// - 拒む: 状態の無いプロセスなら内部の不変条件の違反
    /// - 後: `process` の新しいスレッドと今のスレッドの割り当てが `mask` @test(sake::guests termproc::the_default_host_matches_windows) @test(sake::guests kernmisc::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    pub(in crate::win) fn confine_process(&mut self, process: ProcessId, mask: Mask) -> Result<(), End> {
        if self.core.process == process {
            self.core.records.confine(mask);
            return Ok(());
        }
        let Some(parked) = self.procs.parked.get_mut(&process) else { return Err(state("状態の無いプロセス")) };
        parked.core.records.confine(mask);
        Ok(())
    }

    /// `process` の最初のスレッド (ID はプロセス ID から決まる) の終了コード。動いていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: スレッドの記録に終了コードがあればそれ、プロセスが終わっていればプロセスの終了コード (プロセスの終わりで終えたスレッド)、
    ///   他は `None` (guest/childproc.golden の exitthread.after) @test(sake::guests childproc::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号と終了コードはどの値でも (覚えた値を返すだけ)
    pub(crate) fn main_thread_exit_code(&self, process: ProcessId) -> Result<Option<u32>, End> {
        let recorded = self.core_of(process).and_then(|core| core.records.code(super::main_thread_id(core.pid)).ok().flatten());
        match recorded {
            Some(code) => Ok(Some(code)),
            None => self.process_exit_code(process),
        }
    }
}

/// 終わる子のプロセスのハンドルの中身 `object` のうち、システム全体の名前空間に数えたもの。
///
/// # 契約
/// - 拒む: 名前空間に数えないものは `None` @kani(procs_exit_count)
/// - 後: イベント・セマフォ・mutex・待機可能タイマ・写像はその名前空間の項目 @kani(procs_exit_count) @test(sake::guests childproc::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (種類を見るだけ)
pub(super) const fn exit_count(object: &Object) -> Option<Shared> {
    match *object {
        Object::Event(event) => Some(Shared::Event(event.object)),
        Object::Semaphore(semaphore) => Some(Shared::Semaphore(semaphore.object)),
        Object::Timer(timer) => Some(Shared::Timer(timer.object)),
        Object::Mutex(mutex) => Some(Shared::Mutex(mutex.key)),
        Object::Section(key, _) => Some(Shared::Section(key)),
        Object::Null
        | Object::Pipe(_)
        | Object::ConsoleOutput(_)
        | Object::File(_)
        | Object::Thread(_)
        | Object::Key(..)
        | Object::Desktop
        | Object::Station
        | Object::Process(_)
        | Object::Change(_) | Object::Port(_)
        | Object::ChildProcess(_)
        | Object::ChildThread(_)
        | Object::Token(..)
        | Object::Socket(_)
        | Object::Snapshot(_) | Object::Directory(_) => None,
    }
}

#[cfg(kani)]
mod proofs;
