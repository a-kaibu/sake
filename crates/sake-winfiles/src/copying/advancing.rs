//! 進みの手続きの答えに従って写しを進め、終える。

use sake_host::{Change, Relocate, Relocation};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::Marks;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Reporting};
use sake_winapi::step::{Answer, Halt, Step};

use super::{Copied, Copying, Job, Progress, failed};
use crate::files::{Span, Usage};
use crate::relocating::rules::copied;
use crate::stamps::Entry;

/// 進みの手続きを呼ぶ間隔。
const CHUNK: u64 = 0x10_0000;

/// 進みの手続きの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// `PROGRESS_CONTINUE` と、測った他の値。
    Continue,
    /// `PROGRESS_CANCEL`: 写し先を消す。
    Cancel,
    /// `PROGRESS_STOP`: 中身を写す前なら写し先を残し、後なら消す。
    Stop,
    /// `PROGRESS_QUIET`: 手続きを呼ばずに続ける。
    Quiet,
}

/// 手続きの答え `value` の意味。`first` は最初の呼び出しか。
///
/// # 契約
/// - 拒む: 最初の呼び出しの 5 以上 (残る中身を測っていない) は `None`
/// - 後: 1 は Cancel、2 は Stop、3 は Quiet、他は Continue (guest/copyex.golden)
pub(super) const fn verdict(value: u32, first: bool) -> Option<Verdict> {
    match value {
        1 => Some(Verdict::Cancel),
        2 => Some(Verdict::Stop),
        3 => Some(Verdict::Quiet),
        0 | 4 => Some(Verdict::Continue),
        _ if first => None,
        _ => Some(Verdict::Continue),
    }
}

/// 進みの手続きを、理由 `reason` (1 はストリームの切り替え、0 は塊の完了) で呼ぶ。呼ぶ前に最後のエラーを `error` にする
/// (`None` なら変えない)。
pub(super) fn call(job: Job, progress: Progress, reason: u32, error: Option<WinError>) -> Step<Reporting, Job> {
    let wide = |value: u64| {
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])].map(Argument::Value)
    };
    let mut args = Vec::with_capacity(13);
    for value in [job.total, job.done, job.total, job.done] {
        args.extend(wide(value));
    }
    args.extend([1, reason, progress.source, progress.target, progress.data].map(Argument::Value));
    let invoke = Invoke { target: progress.routine, args };
    Step::Ask(Reporting { error: error.map(WinError::number), invoke }, job)
}

/// 進みの手続きが `result` を返した後の続き。
pub(super) fn returned(state: &mut dyn Copying, mut job: Job, result: u32) -> Copied {
    let quiet = job.progress.is_some_and(|progress| progress.quiet);
    let answer = if quiet { Verdict::Continue } else { verdict(result, !job.written).ok_or(Halt::Refused(Kernel32Case::CopyVerdictFirst.into()))? };
    if answer == Verdict::Quiet {
        let progress = job.progress;
        job.progress = progress.map(|progress| Progress { quiet: true, ..progress });
    }
    advance(state, job, answer)
}

/// pbCancel の指す値が 0 でないか。読めなければ、中身を写す前はハンドルを閉じて 0 のままの写し先を残して例外にする
/// (guest/copyex.golden の cancel unreadable)。
fn canceled(state: &mut dyn Copying, job: &Job) -> Result<bool, Halt> {
    if job.cancel == 0 {
        return Ok(false);
    }
    match state.guest().words::<1>(Va::new(job.cancel)) {
        Ok([flag]) => Ok(flag != 0),
        Err(Halt::Fault(fault)) if !job.written => {
            settle(state, job)?;
            Err(Halt::Fault(fault))
        }
        Err(Halt::Fault(_)) => Err(Halt::Refused(Kernel32Case::CopyExCancelLost.into())),
        Err(halt) => Err(halt),
    }
}

/// 中身を写す。写した範囲に錠があれば測っていない。
fn write_contents(state: &mut dyn Copying, job: &mut Job) -> Result<(), Halt> {
    let how = Relocation { how: Relocate::Copy, replace: true };
    state.shift(&job.from, &job.to, how).map_err(Halt::Storage)?;
    job.written = true;
    let whole = Span::within(sake_geom::Span { start: 0, len: job.total });
    let (from, to) = (job.from.folded(), job.to.folded());
    let files = state.table();
    if files.locked(&from, whole, Usage::Read) || files.locked(&to, whole, Usage::Write) {
        return Err(Halt::Refused(Kernel32Case::CopyExLocked.into()));
    }
    Ok(())
}

/// 手続きの答え `answer` と取り消しの印に従って、写しを進める。
pub(super) fn advance(state: &mut dyn Copying, mut job: Job, answer: Verdict) -> Copied {
    let canceled = canceled(state, &job)?;
    match answer {
        Verdict::Cancel => return abort(state, &job, true),
        Verdict::Stop => return abort(state, &job, job.written),
        Verdict::Continue | Verdict::Quiet => {}
    }
    if canceled {
        return abort(state, &job, true);
    }
    // 中身を写した直後の呼び出しの前は、最後のエラーが 0。
    let mut error = None;
    if !job.written {
        write_contents(state, &mut job)?;
        error = (job.total > 0).then_some(WinError::SUCCESS);
    }
    if let Some(progress) = job.progress.filter(|progress| !progress.quiet)
        && job.done < job.total
    {
        job.done = job.total.min(job.done.saturating_add(CHUNK));
        return Ok(call(job, progress, 0, error));
    }
    finish(state, &job)
}

/// 写し終えた (か、中身を写す前に止めて写し先を残した) 写し先の記録を整えて、ハンドルを閉じる。
fn settle(state: &mut dyn Copying, job: &Job) -> Result<(), Halt> {
    let (from, to) = (job.from.folded(), job.to.folded());
    let now = state.clock();
    state.table().replaced(&to, job.total);
    state.table().wrote_copy(&from, &to, job.over, now);
    state.keep(to.clone(), Marks::File(copied(job.source, job.target)));
    state.told_copy(&to, job.before, job.total)?;
    release(state, job)
}

/// 手続きに渡したハンドルを閉じる (手続きが閉じていれば何もしない)。
fn release(state: &mut dyn Copying, job: &Job) -> Result<(), Halt> {
    let Some(progress) = job.progress else { return Ok(()) };
    for handle in [progress.source, progress.target] {
        state.close_file_handle(sake_winapi::args::Handle(handle))?;
    }
    Ok(())
}

/// 写し終えて TRUE。長さのある写しは最後のエラーを 0 にする (長さ 0 は手続きの残したまま)。
fn finish(state: &mut dyn Copying, job: &Job) -> Copied {
    settle(state, job)?;
    let error = (job.total > 0 || job.progress.is_none()).then_some(WinError::SUCCESS);
    Ok(Step::Done(Answer { error, ..Answer::new(1) }))
}

/// 写しをやめて `ERROR_REQUEST_ABORTED`。`delete` なら写し先を消し、そうでなければ残す。
fn abort(state: &mut dyn Copying, job: &Job, delete: bool) -> Copied {
    if delete {
        if state.watching() {
            return Err(Halt::Refused(Kernel32Case::CopyExWatched.into()));
        }
        release(state, job)?;
        let folded = job.to.folded();
        if state.table().in_table(&folded) {
            return Err(Halt::Refused(Kernel32Case::CopyExHeld.into()));
        }
        state.apply(&job.to, Change::RemoveFile).map_err(Halt::Storage)?;
        let now = state.clock();
        state.table().removed(&folded, Entry::File, now);
    } else {
        settle(state, job)?;
    }
    failed(WinError::REQUEST_ABORTED)
}
