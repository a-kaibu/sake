//! 共有と排他の、待つこともできる範囲の錠 (kernel32 の LockFileEx・UnlockFileEx)。
//!
//! 範囲の始まりは OVERLAPPED の位置で、結果は OVERLAPPED の Internal (NTSTATUS) にも書く。イベントでないハンドルは、無いのと同じに扱う
//! (読み書きは ERROR_INVALID_HANDLE で断る)。UnlockFileEx はイベントを使わない。LOCKFILE_FAIL_IMMEDIATELY が無ければ、
//! ぶつかる錠が外れるまでスレッドが待つ。待っている錠は、どの錠が外れたときも並んだ順に確かめ、掛けられるものを全て掛ける
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。

use sake_save::Save;
use std::collections::VecDeque;

use kome::{ThreadId, WaitOutcome};

use crate::end::End;
use crate::svc::files::{FileKey, Files, Hold, Span};
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::notice;
use crate::win::kernel32::notice::{Notice, finished};
use crate::win::kernel32::overlapped::Status;
use crate::win::env::Env;
use crate::win::{Core, Pending, Reply, state};

/// 錠が外れるのを待つスレッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Waiting {
    /// 待っているスレッド。
    #[save(1)]
    pub thread: ThreadId,
    /// 掛けるハンドル。
    #[save(2)]
    pub key: FileKey,
    /// 掛ける範囲。
    #[save(3)]
    pub span: Span,
    /// 掛け方。
    #[save(4)]
    pub hold: Hold,
}

/// 錠を待つスレッドの列 (並んだ順)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct LockWaits(VecDeque<Waiting>);

impl LockWaits {
    /// 列の終わりに並ぶ。
    ///
    /// # 契約
    /// - 後: 前から並んでいるものの後ろに入る @test(sake::guests filelock::the_default_host_matches_windows)
    /// - 変える: self
    pub fn line_up(&mut self, waiting: Waiting) {
        self.0.push_back(waiting);
    }

    /// 今掛けられる錠を並んだ順に掛け、掛けたものを列から外して返す。
    ///
    /// # 契約
    /// - 後: 並んだ順に、前に掛けたものも踏まえて掛けられる錠を全て `files` に掛け、列から外して返す。他は列に残る @test(freed_locks_go_to_the_waiting_in_line)
    /// - 変える: files, self
    fn grant(&mut self, files: &mut Files) -> Vec<Waiting> {
        let mut granted = Vec::new();
        self.0.retain(|waiting| {
            let got = files.lock(waiting.key, waiting.span, waiting.hold);
            if got {
                granted.push(*waiting);
            }
            !got
        });
        granted
    }

    /// 終わったスレッドの待ちを列から外し、使っていたファイルを返す。
    ///
    /// # 契約
    /// - 拒む: 待っていなければ `None`
    /// - 後: `thread` の待ちを列から外し、掛けようとしたハンドルを返す @test(an_ended_thread_leaves_the_lock_line)
    /// - 変える: self
    pub(in crate::win) fn forget(&mut self, thread: ThreadId) -> Option<FileKey> {
        let at = self.0.iter().position(|waiting| waiting.thread == thread)?;
        self.0.remove(at).map(|waiting| waiting.key)
    }

    /// `key` のハンドルで待っているスレッドがいるか。
    ///
    /// # 契約
    /// - 後: `key` のハンドルの待ちが列にあるか @test(an_ended_thread_leaves_the_lock_line)
    pub(in crate::win) fn waits_on(&self, key: FileKey) -> bool {
        self.0.iter().any(|waiting| waiting.key == key)
    }
}

/// 錠の待ちが解けた (錠は [`freed`] が掛けてある)。
///
/// # 契約
/// - 拒む: 合図の他で解ければ内部の不変条件の違反
/// - 後: [`finished`] の答えを返し、待つ間保持したイベントを放す @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 結果を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Notice, WaitOutcome) -> Result<Reply, End>)]
pub(in crate::win) fn woken(ctx: &mut Ctx<'_, '_, Kernel32>, notice: Notice, outcome: WaitOutcome) -> Result<Reply, End> {
    if !matches!(outcome, WaitOutcome::Signaled { .. }) {
        return Err(state("錠の待ちが合図の他で解けた"));
    }
    let reply = finished(ctx, Some(notice), Status::Success, 0)?;
    notice::left(ctx, notice)?;
    Ok(reply)
}

/// 錠が外れた (UnlockFile・UnlockFileEx・ハンドルを閉じた・スレッドが終わった): 待っている錠のうち掛けられるものを掛けて、そのスレッドを起こす。
///
/// # 契約
/// - 拒む: 待つスレッドの合図が無いか送れなければ `End`
/// - 後: 掛けられた錠のファイルの要求を終え、並んだ順にスレッドを起こす @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: core, dll, env
/// - 失敗: 変えうる core, dll, env — 錠を掛けた後で起こす途中で止まる
#[flux_rs::spec(fn(&mut Kernel32, &mut Core, &mut Env) -> Result<(), End>)]
pub fn freed(dll: &mut Kernel32, core: &mut Core, env: &mut Env<'_>) -> Result<(), End> {
    for granted in dll.lock_waits.grant(&mut core.files) {
        core.files.end(granted.key, 0, None, env.host);
        super::park::wake(&dll.parking, env, (core.process, granted.thread))?;
    }
    Ok(())
}

/// 待ち `pending` のまま終わったスレッド `thread` の後始末: 錠の列から外し、待つ間保持していた OVERLAPPED のイベントを放す。
///
/// # 契約
/// - 拒む: イベントを放せなければ `End`
/// - 後: 錠を待っていればそのファイルの要求を終え、プロセスが生きていれば (`alive`) 保持していたイベントを放す @test(sake::guests overlap::the_default_host_matches_windows)
/// - 変える: core, dll, env
/// - 失敗: 変えうる core, dll, env — 要求を終えた後で、イベントを放せずに止まる
#[flux_rs::spec(fn(&mut Kernel32, &mut Core, &mut Env, (ThreadId, Option<Pending>), bool) -> Result<(), End>)]
pub(in crate::win) fn thread_exited(dll: &mut Kernel32, core: &mut Core, env: &mut Env<'_>, (thread, pending): (ThreadId, Option<Pending>), alive: bool) -> Result<(), End> {
    if let Some(file) = dll.lock_waits.forget(thread) {
        core.files.end(file, 0, None, env.host);
    }
    if let Some(event) = pending.and_then(Pending::held_event).filter(|_| alive) {
        env.kernel.release_object(core.process, event)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
