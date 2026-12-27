//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。規則は guest/copyex.golden。
//!
//! 進みの手続きがあれば、写し元と写し先を OVERLAPPED のハンドルで開き (手続きに渡す)、写し先を元の長さの 0 で
//! 埋めて作ってから最初の呼び出しをする。中身は最初の呼び出しの後で写し、続けて 1 MiB ごとに呼ぶ
//! (2 回目の呼び出しの時点で、写し先には全部の中身がある)。

use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, HostPath, Relocate, Relocation};
use crate::svc::attributes::Marks;
use crate::svc::files::{Span, Usage};
use crate::svc::stamps::Entry;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::relocate::copied;
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, close, notify};

/// 進みの手続きを呼ぶ間隔。
const CHUNK: u64 = 0x10_0000;

/// 進みの手続きの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// PROGRESS_CONTINUE と、測った他の値。
    Continue,
    /// PROGRESS_CANCEL: 写し先を消す。
    Cancel,
    /// PROGRESS_STOP: 中身を写す前なら写し先を残し、後なら消す。
    Stop,
    /// PROGRESS_QUIET: 手続きを呼ばずに続ける。
    Quiet,
}

/// 手続きの答え `value` の意味。`first` は最初の呼び出しか。
///
/// # 契約
/// - 拒む: 最初の呼び出しの 5 以上 (残る中身を測っていない) は `None`
/// - 後: 1 は Cancel、2 は Stop、3 は Quiet、他は Continue (guest/copyex.golden)
const fn verdict(value: u32, first: bool) -> Option<Verdict> {
    match value {
        1 => Some(Verdict::Cancel),
        2 => Some(Verdict::Stop),
        3 => Some(Verdict::Quiet),
        0 | 4 => Some(Verdict::Continue),
        _ if first => None,
        _ => Some(Verdict::Continue),
    }
}

/// 写しの進み。進みの手続きが戻るまで持ち越す。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 元の道筋。
    #[save(1)]
    pub from: HostPath,
    /// 写し先の道筋。
    #[save(2)]
    pub to: HostPath,
    /// 元の長さ。
    #[save(3)]
    pub total: u64,
    /// 知らせた長さ。
    #[save(4)]
    pub done: u64,
    /// 中身を写したか。
    #[save(5)]
    pub written: bool,
    /// 進みの手続きと、渡すハンドル (手続きが無ければ無し)。
    #[save(6)]
    pub progress: Option<Progress>,
    /// pbCancel (NULL なら 0)。
    #[save(7)]
    pub cancel: u32,
    /// 前から写し先が在ったか。
    #[save(8)]
    pub over: bool,
    /// 写す前の写し先の長さ (変化の通知のため)。
    #[save(9)]
    pub before: Option<u64>,
    /// 写す前の元の印。
    #[save(10)]
    pub source: Option<Marks>,
    /// 写す前の写し先の印。
    #[save(11)]
    pub target: Option<Marks>,
}

/// 進みの手続きの呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Progress {
    /// 手続き。
    #[save(1)]
    pub routine: u32,
    /// lpData。
    #[save(2)]
    pub data: u32,
    /// 元を開いたハンドル。
    #[save(3)]
    pub source: u32,
    /// 写し先を開いたハンドル。
    #[save(4)]
    pub target: u32,
    /// PROGRESS_QUIET が返った。
    #[save(5)]
    pub quiet: bool,
}

/// 進みの手続きを、理由 `reason` (1 はストリームの切り替え、0 は塊の完了) で呼ぶ。
pub fn call(job: Job, progress: Progress, reason: u32) -> Reply {
    let wide = |value: u64| {
        let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
        [u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h])].map(Arg::Value)
    };
    let mut args = Vec::with_capacity(13);
    for value in [job.total, job.done, job.total, job.done] {
        args.extend(wide(value));
    }
    args.extend([1, reason, progress.source, progress.target, progress.data].map(Arg::Value));
    Reply::Call(Callback { target: progress.routine, args, then: Then::CopyProgress(Box::new(job)) })
}

/// 進みの手続きが `result` を返した後の続き。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Job, u32) -> Result<Reply, End>)]
pub(in crate::win) fn returned(ctx: &mut Ctx<'_, '_, Kernel32>, mut job: Job, result: u32) -> Result<Reply, End> {
    let quiet = job.progress.is_some_and(|progress| progress.quiet);
    let answer = if quiet { Verdict::Continue } else { verdict(result, !job.written).ok_or_else(|| unsupported("CopyFileExA", Kernel32Case::CopyVerdictFirst))? };
    if answer == Verdict::Quiet {
        let progress = job.progress;
        job.progress = progress.map(|progress| Progress { quiet: true, ..progress });
    }
    advance(ctx, job, answer)
}

/// 手続きの答え `answer` と取り消しの印に従って、写しを進める。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Job, Verdict) -> Result<Reply, End>)]
pub fn advance(ctx: &mut Ctx<'_, '_, Kernel32>, mut job: Job, answer: Verdict) -> Result<Reply, End> {
    let canceled = if job.cancel == 0 {
        false
    } else {
        match ctx.read_or_raise::<u32>(Va::new(job.cancel))? {
            Ok(flag) => flag != 0,
            // 中身を写す前の例外は、ハンドルを閉じて 0 のままの写し先を残す (guest/copyex.golden の
            // cancel unreadable)。
            Err(reply) if !job.written => {
                settle(ctx, &job)?;
                return Ok(reply);
            }
            Err(_) => return Err(unsupported("CopyFileExA", Kernel32Case::CopyExCancelLost)),
        }
    };
    match answer {
        Verdict::Cancel => return abort(ctx, job, true),
        Verdict::Stop => {
            let delete = job.written;
            return abort(ctx, job, delete);
        }
        Verdict::Continue | Verdict::Quiet => {}
    }
    if canceled {
        return abort(ctx, job, true);
    }
    if !job.written {
        let how = Relocation { how: Relocate::Copy, replace: true };
        ctx.env().host.relocate(&job.from, &job.to, how).map_err(End::Host)?;
        job.written = true;
        let whole = Span::within(sake_geom::Span { start: 0, len: job.total });
        let files = &ctx.core().files;
        if files.locked(&job.from.folded(), whole, Usage::Read) || files.locked(&job.to.folded(), whole, Usage::Write) {
            return Err(unsupported("CopyFileExA", Kernel32Case::CopyExLocked));
        }
        if job.total > 0 {
            ctx.set_last_error(WinError::SUCCESS)?;
        }
    }
    if let Some(progress) = job.progress.filter(|progress| !progress.quiet)
        && job.done < job.total
    {
        job.done = job.total.min(job.done.saturating_add(CHUNK));
        return Ok(call(job, progress, 0));
    }
    finish(ctx, job)
}

/// 写し終えた (か、中身を写す前に止めて写し先を残した) 写し先の記録を整えて、ハンドルを閉じる。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Job) -> Result<(), End>)]
fn settle(ctx: &mut Ctx<'_, '_, Kernel32>, job: &Job) -> Result<(), End> {
    let (from, to) = (job.from.folded(), job.to.folded());
    let now = file_time(ctx);
    let files = &mut ctx.parts().1.files;
    files.replaced(&to, job.total);
    files.wrote_copy(&from, &to, job.over, now);
    files.mark(to.clone(), Marks::File(copied(job.source, job.target)));
    let (_, core, env) = ctx.parts();
    notify::copied(core, env, &to, job.before, job.total)?;
    release(ctx, job)
}

/// 手続きに渡したハンドルを閉じる (手続きが閉じていれば何もしない)。
fn release(ctx: &mut Ctx<'_, '_, Kernel32>, job: &Job) -> Result<(), End> {
    let Some(progress) = job.progress else { return Ok(()) };
    for handle in [Handle(progress.source), Handle(progress.target)] {
        if let Some(object @ Object::File(_)) = ctx.core().handles.get(handle) {
            close::close(ctx, handle, object)?;
        }
    }
    Ok(())
}

/// 写し終えて TRUE。長さのある写しは最後のエラーを 0 にする (長さ 0 は手続きの残したまま)。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Job) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Kernel32>, job: Job) -> Result<Reply, End> {
    settle(ctx, &job)?;
    if job.total > 0 || job.progress.is_none() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(TRUE))
}

/// 写しをやめて ERROR_REQUEST_ABORTED。`delete` なら写し先を消し、そうでなければ残す。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Job, bool) -> Result<Reply, End>)]
fn abort(ctx: &mut Ctx<'_, '_, Kernel32>, job: Job, delete: bool) -> Result<Reply, End> {
    if delete {
        notify::refuse_watched(ctx, "CopyFileExA", Kernel32Case::CopyExWatched)?;
        release(ctx, &job)?;
        let folded = job.to.folded();
        if ctx.core().files.in_table(&folded) {
            return Err(unsupported("CopyFileExA", Kernel32Case::CopyExHeld));
        }
        ctx.env().host.change(&job.to, Change::RemoveFile).map_err(End::Host)?;
        let now = file_time(ctx);
        ctx.parts().1.files.removed(&folded, Entry::File, now);
    } else {
        settle(ctx, &job)?;
    }
    ctx.fail(WinError::REQUEST_ABORTED, FALSE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_past_the_measured_values_continue_only_after_the_first_call() {
        for value in 0..16 {
            let expected = match value {
                1 => Verdict::Cancel,
                2 => Verdict::Stop,
                3 => Verdict::Quiet,
                _ => Verdict::Continue,
            };
            assert_eq!(verdict(value, false), Some(expected), "{value}");
            assert_eq!(verdict(value, true), (value <= 4).then_some(expected), "{value}");
        }
    }
}
