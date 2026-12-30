//! 複数のプロセス: 動いているプロセスの状態と、休んでいるプロセスの状態の入れ替え。
//!
//! [`Windows`] の欄のうち、プロセスごとのもの (核と、[`dlls::Own`] の DLL の状態) は、いま扱っているプロセスの分だけが欄にあり、他のプロセスの分は [`Parked`] にしまう。スレッドの
//! 出来事を扱う前に、そのスレッドのプロセスへ入れ替える ([`Windows::enter_thread`])。
//!
//! システム全体のもの (ウィンドウとメッセージ、GDI、入力文脈、レジストリ、名前つきのカーネルオブジェクトの
//! 名前空間と mutex) は入れ替えない。kernel32 の欄のうち名前空間 (`objects`)・mutex (`mutexes`)・写像 (`mappings`、名前は
//! 名前空間にある)・コンソール (`consoles`)・読み込みの途中の写像 (`section_reads`、同じファイルを他のプロセスが書くか移せば効く) はシステム全体なので、入れ替えた後で戻す ([`Windows::exchange`])。休んでいるプロセスの `Kernel32` の
//! その五つの欄は使わない (空のまま)。

use sake_kernel32_core::counts::Tally;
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
mod exit;

/// 複数のプロセスの、システム全体の覚え。
#[derive(Debug, Save)]
pub(super) struct Procs {
    /// 最初のプロセス (実行ファイルから始めたもの)。これが回収されると実行が終わる。
    pub(super) root: ProcessId,
    /// 休んでいるプロセスの、プロセスごとの状態。
    pub(super) parked: BTreeMap<ProcessId, Parked>,
    /// 次に作るプロセスのプロセス ID。
    pub(super) next_pid: u32,
    /// 回収された子のプロセス (親のハンドルが問う)。
    pub(super) ended: BTreeMap<ProcessId, Ended>,
    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    busy: u64,
}

/// 回収された子のプロセスの、ハンドルが残る間に答えるもの。
#[derive(Clone, Copy, Debug, Save)]
pub(super) struct Ended {
    /// 終了コード。
    code: u32,
    /// 終わったときの CPU の割り当て (guest/termproc.golden の child.ended.kept)。
    affinity: Mask,
}

impl Procs {
    /// 最初のプロセスだけの覚え。
    ///
    /// # 契約
    /// - 後: 最初のプロセスが `root`、休んでいるプロセスも回収した子も無く、次のプロセス ID が `next_pid` @test(sake::guests childproc::the_default_host_matches_windows)
    pub(super) const fn new(root: ProcessId, next_pid: u32) -> Procs {
        Procs { root, parked: BTreeMap::new(), next_pid, ended: BTreeMap::new(), busy: 0 }
    }
}

/// 休んでいるプロセスの、プロセスごとの状態。
#[derive(Debug, Save)]
pub(super) struct Parked {
    pub(super) core: Core,
    /// DLL の状態。
    pub(super) own: dlls::Own,
    pub(super) win16: win16::Win16,
    /// x64 のプログラムの状態。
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
    #[flux_rs::spec(fn(&mut Self, ThreadId, u64) -> Result<(), End>)]
    pub(crate) fn charge(&mut self, thread: ThreadId, nanos: u64) -> Result<(), End> {
        let id = self.core.threads.get(&thread).ok_or(state("時間を付けるスレッドの状態が無い"))?.id;
        self.core.records.charge(id, nanos).ok_or(state("時間を付けるスレッドの記録が無い"))?;
        self.procs.busy = Tally { sum: self.procs.busy, more: nanos }.total();
        Ok(())
    }

    /// 始まりから全てのプロセスが使った CPU の時間 (ナノ秒)。
    ///
    /// # 契約
    /// - 後: [`Windows::charge`] で付けた時間の和 @test(sake::cputime computing_threads_are_charged_the_cpu_time)
    pub(super) const fn busy_nanos(&self) -> u64 {
        self.procs.busy
    }

    /// 番号 `id` のスレッドが、休んでいる終わっていないプロセスにあるか。
    ///
    /// # 契約
    /// - 後: 動いているプロセスの他の、終わっていないプロセスに番号 `id` のスレッドがあれば真 @test(sake::guests procthr::the_default_host_matches_windows)
    pub(super) fn foreign_thread(&self, id: u32) -> bool {
        self.procs.parked.values().any(|parked| parked.core.exit.is_none() && parked.core.threads.values().any(|thread| thread.id == id))
    }

    /// 進行中の要求 `io` を待つスレッドのプロセスを動いているプロセスにする。どのプロセスも待っていなければ
    /// 何もしない。
    ///
    /// # 契約
    /// - 拒む: [`Windows::switch_to`] の拒むもの
    /// - 後: `io` を待つプロセスがあれば、その状態が欄にある @test(sake::guests childproc::the_default_host_matches_windows)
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

#[cfg(kani)]
mod proofs;
