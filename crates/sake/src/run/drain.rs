//! kome の Effect の処理 (待ちの解け・スレッドとプロセスの終わり・回収・読み書きの要求)。どのプロセスのスレッドの出来事も、
//! 扱う前にそのプロセスへ入れ替える ([`crate::win::Windows::enter_thread`])。

use crate::win::leaf::Leaves;
use kome::{BackingId, Effect};

use super::{Executor, Runtime};
use crate::end::{Broken, End};
use crate::host::Host;
use crate::mem::{Reclaimed, UnknownBacking};
use crate::win::Windows;

impl<H: Host, X: Executor, L: Leaves> Runtime<H, X, L> {
    /// kome が実体を回収した。内容の台帳に照らし、置いてあった内容を解放するか、置けなかった実体の
    /// 項目を消す (ゲストへ確保の失敗を返した後の、正当な回収)。
    ///
    /// # 契約
    /// - 拒む: 台帳に無い実体 (知らない実体か二度目の回収) なら内部の不変条件の違反 (何も変えない) @test(sake::ledger ledger::an_unplaced_backing_waits_for_its_reclaim)
    /// - 後: 台帳から実体の項目を消し、置いてあった内容を解放する @test(sake::vmfail vmfail::a_refused_allocation_reaches_the_guest)
    /// - 変える: self.backings
    /// - 失敗: 何も変えない @test(sake::ledger ledger::an_unplaced_backing_waits_for_its_reclaim)
    pub(super) fn reclaimed(&mut self, backing: BackingId) -> Result<(), End> {
        match self.backings.remove(backing) {
            Ok(Reclaimed::Freed | Reclaimed::Unplaced) => Ok(()),
            Err(UnknownBacking) => Err(End::Broken(Broken::State("台帳に無い実体が回収された"))),
        }
    }

    /// kome の Effect を全て処理する。プロセスが回収されたら終わり方を返す。
    pub(super) fn drain(&mut self, win: &mut Windows) -> Result<Option<End>, End> {
        while let Some(effect) = self.poll_effect() {
            match effect {
                // 実行器は実行権を返してから互換層を呼ぶので、中断を求められる実行は残っていない。
                Effect::Interrupt { .. } | Effect::ObjectReclaimed { .. } => {}
                Effect::WaitDone { thread, outcome } => {
                    win.enter_thread(&self.kernel, thread)?;
                    let (mut env, mut loans) = self.entered(win)?;
                    win.wait_done(&mut loans, &mut env, thread, outcome)?;
                }
                Effect::ThreadExited { thread, code, process } => {
                    win.switch_to(process)?;
                    let (mut env, mut loans) = self.entered(win)?;
                    win.thread_exited(&mut loans, &mut env, thread, code)?;
                }
                Effect::ProcessExited { code, process } => {
                    // kome が対応を外した (通知は無い) ので、そのプロセスの速い経路の表を捨てる。
                    self.backings.exited(process);
                    win.switch_to(process)?;
                    let (mut env, mut loans) = self.entered(win)?;
                    win.process_exited(&mut loans, &mut env, code)?;
                }
                // 最初のプロセスが回収されたら実行が終わる。子のプロセスは状態を捨てる。
                Effect::ProcessReclaimed { process } if process == win.root() => return self.finish(win).map(Some),
                Effect::ProcessReclaimed { process } => win.forget_process(process)?,
                Effect::BackingReclaimed { backing } => self.reclaimed(backing)?,
                Effect::IoSubmit { io } => self.submit(win, io)?,
                Effect::IoCancel { io } => {
                    // コンソールへの出力は受け付けた時点で終えているので、取り消すものが無い。
                    if let Some(entry) = self.state.in_flight.get_mut(&io) {
                        entry.cancel = true;
                        let now = self.host.now();
                        self.host.cancel(io, now);
                    }
                }
            }
        }
        Ok(None)
    }
}
