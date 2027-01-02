//! プロセスとスレッドの様子の見方。

use super::*;

impl<D: DllState> Ctx<'_, '_, D> {
    /// プロセス (kome の ProcessId)。
    #[must_use]
    pub const fn process(&self) -> kome::ProcessId {
        self.win.core.process
    }

    /// 子のプロセス `process` の終了コード (動いていれば `None`)。
    pub fn process_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.process_exit_code(process)
    }

    /// プロセス `process` を走らせてよい CPU。
    pub fn process_affinity(&self, process: kome::ProcessId) -> Result<Mask, End> {
        self.win.process_affinity(process)
    }

    /// プロセス `process` を走らせてよい CPU を `mask` にする。
    pub fn confine_process(&mut self, process: kome::ProcessId, mask: Mask) -> Result<(), End> {
        self.win.confine_process(process, mask)
    }

    /// プロセス `process` のワーキングセットの大きさを `limits` にする。回収したプロセスは `false`。
    pub fn place_working_set(&mut self, process: kome::ProcessId, limits: sake_kernel32_core::process::working::Limits) -> bool {
        self.win.kernel32_of_mut(process).map(|state| state.choices.working_set = limits).is_some()
    }

    /// 子のプロセス `process` の最初のスレッドの終了コード (動いていれば `None`)。
    pub fn main_thread_exit_code(&self, process: kome::ProcessId) -> Result<Option<u32>, End> {
        self.win.main_thread_exit_code(process)
    }

    /// スレッド `thread` (どのプロセスのものでも) のゲストに見せるプロセス ID とスレッド ID。
    pub fn guest_ids(&self, thread: ThreadId) -> Result<(u32, u32), End> {
        let process = self.env.kernel.process_of(thread).map_err(End::from)?;
        let core = self.win.core_of(process).ok_or(End::Broken(Broken::State("スレッドのプロセスの状態が無い")))?;
        let id = core.threads.get(&thread).map(|entry| entry.id).ok_or(End::Broken(Broken::State("スレッドの状態が無い")))?;
        Ok((core.pid, id))
    }

    /// 番号が `id` のスレッド (動いているプロセスのものも、休んでいるプロセスのものも)。
    ///
    /// # 契約
    /// - 拒む: 番号のスレッドが無いか、終わっていれば `None`
    /// - 後: `guest_ids` がその番号を答えるスレッド @test(sake::guests enumthread::the_default_host_matches_windows)
    #[must_use]
    pub fn thread_numbered(&self, id: u32) -> Option<ThreadId> {
        self.win.cores().find_map(|core| core.threads.iter().find(|(_, state)| state.id == id).map(|(&thread, _)| thread))
    }

    /// kome の資源 `object` の印を一つ立てる (イベントを知らせる・スレッドを起こす)。
    pub fn raise_signal(&mut self, object: kome::ObjectId) -> Result<(), End> {
        self.env.kernel.signal(self.win.core.process, object, kome::SignalOp::Set(1))?;
        Ok(())
    }
}
