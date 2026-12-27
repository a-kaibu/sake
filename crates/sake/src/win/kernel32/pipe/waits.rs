//! 名前のパイプの空きを待つこと (kernel32 の WaitNamedPipeA・WaitNamedPipeW)。
//!
//! 待つスレッドは、その名前のパイプの一つが相手を待つ段階になるか、サーバーの端が全て閉じるか、時間が過ぎるまで
//! 止まる。どちらも、同じ名前を待つ全てのスレッドが一度に済む (Windows 実機 guest/npopen.golden)。

use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{ObjectId, ProcessId, SignalOp, ThreadId, WaitOutcome};

use super::Pipes;
use sake_kernel32_core::pipe::vacancy::{Vacancy, judged};
use crate::end::End;
use crate::host::FoldedPath;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::env::Env;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::{Reply, state};

/// ERROR_SEM_TIMEOUT: 時間のうちに空かなかった。
const SEM_TIMEOUT: WinError = WinError::code::<121>();
/// 空きを待つスレッドと、起こしたスレッドの答え (システム全体)。
#[derive(Debug, Default, Save)]
pub struct Waiters {
    /// 待っているスレッド。
    #[save(1)]
    pub asleep: BTreeMap<ThreadId, Waiter>,
    /// 起こしたスレッドが受け取る答え (空いたら `Ok`)。
    #[save(2)]
    told: BTreeMap<ThreadId, Result<(), WinError>>,
}

/// 名前の空きを待つスレッド。
#[derive(Debug, Save)]
pub struct Waiter {
    /// 待つプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// 空きを知らせる合図。
    #[save(2)]
    pub signal: ObjectId,
    /// 待つパイプの名前。
    #[save(3)]
    pub name: FoldedPath,
}

impl Waiters {
    /// 待っているスレッドが無いか。
    ///
    /// # 契約
    /// - 後: 待っているスレッドが無いか @test(sake::guests npopen::the_default_host_matches_windows)
    pub(super) const fn is_empty(&self) -> bool {
        self.asleep.is_empty()
    }

    /// 終わったスレッドの待ちと答えを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` の待ちも答えも残らない @test(sake::guests npopen::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) fn forget(&mut self, thread: ThreadId) {
        self.asleep.remove(&thread);
        self.told.remove(&thread);
    }
}

impl Pipes {
    /// `name` の名前の空き。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `None`
    /// - 後: 相手を待っているパイプがあれば `Ok`、サーバーの端の開いているパイプが無ければ ERROR_FILE_NOT_FOUND @test(sake::guests npopen::the_default_host_matches_windows)
    #[must_use]
    pub fn vacancy(&self, name: &FoldedPath) -> Option<Result<(), WinError>> {
        judged(self.links.values().map(|pipe| (pipe.served && pipe.name.as_ref() == Some(name)).then(|| pipe.link.stage()))).map(|vacancy| match vacancy {
            Vacancy::Free => Ok(()),
            Vacancy::Missing => Err(WinError::FILE_NOT_FOUND),
        })
    }

    /// `name` の最初のパイプの決めた、空きを待つミリ秒。
    ///
    /// # 契約
    /// - 拒む: サーバーの端の開いているパイプが無ければ `None`
    /// - 後: 最初に作ったときの時間 @test(sake::guests npopen::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 時間はどの値でも (覚えたものを返すだけ)
    #[flux_rs::spec(fn(&Pipes, &FoldedPath) -> Option<u32>)]
    #[must_use]
    pub fn patience(&self, name: &FoldedPath) -> Option<u32> {
        self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family.patience)
    }
}

/// `name` のパイプの段階か数が変わった。空いたか無くなったら、待っている全てのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待っているスレッドを起こせなければ `End`
/// - 後: 空きも、名前が無くなることも、待っている全てのスレッドの答えになる @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: dll, env
/// - 失敗: 変えうる dll, env — 答えを覚えた後で起こす途中で止まる
pub fn stir(dll: &mut Kernel32, env: &mut Env<'_>, name: &FoldedPath) -> Result<(), End> {
    let pipes = &mut dll.pipes;
    if pipes.waiters.is_empty() {
        return Ok(());
    }
    let Some(answer) = pipes.vacancy(name) else { return Ok(()) };
    let mut woken = Vec::new();
    for (thread, waiter) in &pipes.waiters.asleep {
        if waiter.name == *name {
            woken.push((*thread, waiter.process, waiter.signal));
        }
    }
    for (thread, process, signal) in woken {
        pipes.waiters.asleep.remove(&thread);
        pipes.waiters.told.insert(thread, answer);
        env.kernel.signal(process, signal, SignalOp::Set(1))?;
    }
    Ok(())
}

/// 名前の空きの待ちが解けた。
///
/// # 契約
/// - 拒む: 合図か時間の他で解けたか、合図で解けて答えが無ければ内部の不変条件の違反
/// - 後: 空いたなら TRUE、名前が無くなったなら ERROR_FILE_NOT_FOUND、時間が過ぎたなら ERROR_SEM_TIMEOUT で FALSE @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, outcome: WaitOutcome) -> Result<Reply, End> {
    let thread = ctx.thread();
    let told = ctx.dll_mut().pipes.waiters.told.remove(&thread);
    ctx.dll_mut().pipes.waiters.forget(thread);
    match (told, outcome) {
        (Some(Ok(())), WaitOutcome::Signaled { .. }) => Ok(Reply::Return(TRUE)),
        (Some(Err(error)), WaitOutcome::Signaled { .. }) => ctx.fail(error, FALSE),
        (None, WaitOutcome::TimedOut) => ctx.fail(SEM_TIMEOUT, FALSE),
        (None | Some(_), WaitOutcome::Signaled { .. } | WaitOutcome::AllSignaled | WaitOutcome::TimedOut | WaitOutcome::Interrupted) => Err(state("空きの待ちの答えと解け方が合わない")),
    }
}
