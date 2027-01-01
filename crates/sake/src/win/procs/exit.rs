//! プロセスの終わりと、終わりの番号。

use super::*;

impl Windows {
    /// 終わるプロセスのハンドルのうち、システム全体の名前空間に数えたもの (イベント・セマフォ・mutex・待機可能タイマ・写像) を閉じたと数え、パイプの端を閉じ、写像の見え方を外したと数え、
    /// 見張っていたディレクトリの変化の通知と、動いている周期のタイマを表から消す。保持は kome がプロセスの終わりに放す。
    ///
    /// # 契約
    /// - 拒む: 名前空間に登録の無いハンドルなら内部の不変条件の違反
    /// - 後: 各ハンドルの数を一つずつ減らし、最後のハンドルなら名前を消す (mutex は状態も消す)。写像は、ハンドルも見え方もどのプロセスにも無くなれば表から外して実体の参照を放す (guest/sharemap.golden の kept.*・view.*・orphan.*)。他のプロセスが開いたものは残る。待機可能タイマは他のプロセスで動き続け、終わったスレッドの持っていた mutex は捨てられたものとして他のプロセスの待ちを解く @test(sake::guests timershare::the_default_host_matches_windows)。このプロセスの変化の通知は表に無い @test(sake::guests childproc::the_default_host_matches_windows) @test(sake::guests chgchild::the_default_host_matches_windows)
    /// - 失敗: 変えうる env, self.core, self.own.kernel32 — 途中まで数えて止まる
    pub(in crate::win) fn close_shared_at_exit(&mut self, env: &mut Env<'_>) -> Result<(), End> {
        use super::super::kernel32::objects::Closed;
        self.core.watches.forget(self.core.process);
        for index in 0..self.core.handles.slot_count() {
            let Some(object) = self.core.handles.slot(index) else { continue };
            if let Object::Pipe(end) = object {
                super::super::kernel32::pipe::close(&mut self.own.kernel32, self.core.process, env, end)?;
            }
            match exit_count(&object) {
                Some(Shared::Mutex(key)) => match self.own.kernel32.objects.closed(Shared::Mutex(key)).map_err(state)? {
                    Closed::Open => {}
                    Closed::Last => self.own.kernel32.mutexes.remove(key),
                },
                Some(Shared::Section(key)) => match self.own.kernel32.objects.closed(Shared::Section(key)).map_err(state)? {
                    Closed::Open => {}
                    Closed::Last => {
                        if let Some(unused) = self.own.kernel32.mappings.handles_closed(key).map_err(state)? {
                            mapping::release(env, &mut self.core.files, unused)?;
                        }
                    }
                },
                Some(Shared::Timer(object)) => match self.own.kernel32.objects.closed(Shared::Timer(object)).map_err(state)? {
                    Closed::Open => {}
                    Closed::Last => self.own.kernel32.waitables.forget(&mut self.core.cycles, env.kernel, object, Some(self.core.process))?,
                },
                Some(shared @ (Shared::Event(_) | Shared::Semaphore(_) | Shared::Resource(_))) => drop(self.own.kernel32.objects.closed(shared).map_err(state)?),
                None => {}
            }
        }
        let parked = &self.procs.parked;
        let holder = |shared: Shared| parked.iter().find(|(_, other)| other.core.handles.holds(|object| exit_count(object) == Some(shared))).map(|(process, _)| *process);
        self.own.kernel32.waitables.owner_ended(&mut self.core.cycles, env.kernel, self.core.process, |object| holder(Shared::Timer(object)))?;
        super::super::kernel32::mutex::owner_ended(&mut self.own.kernel32.mutexes, env.kernel, |key| holder(Shared::Mutex(key)))?;
        for section in self.own.kernel32.space.allocations.values().filter_map(|allocation| allocation.section()) {
            if let Some(unused) = self.own.kernel32.mappings.view_removed(section).map_err(state)? {
                mapping::release(env, &mut self.core.files, unused)?;
            }
        }
        Ok(())
    }

    /// `process` の終了コード。動いていれば `None`。
    ///
    /// # 契約
    /// - 拒む: 状態も終了の記録も無いプロセスなら内部の不変条件の違反
    /// - 後: 状態があればその終了コード (動いていれば `None`)、回収されていれば覚えた終了コード @test(sake::guests childproc::the_default_host_matches_windows)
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
    pub(crate) fn main_thread_exit_code(&self, process: ProcessId) -> Result<Option<u32>, End> {
        let recorded = self.core_of(process).and_then(|core| core.records.code(super::super::main_thread_id(core.pid)).ok().flatten());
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
pub(in crate::win) const fn exit_count(object: &Object) -> Option<Shared> {
    match *object {
        Object::Event(event) => Some(Shared::Event(event.object)),
        Object::Semaphore(semaphore) => Some(Shared::Semaphore(semaphore.object)),
        Object::Timer(timer) => Some(Shared::Timer(timer.object)),
        Object::Mutex(mutex) => Some(Shared::Mutex(mutex.key)),
        Object::Section(key, _) => Some(Shared::Section(key)),
        Object::Shared(shared) => Some(Shared::Resource(shared.key)),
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
