//! 進みを知らせるファイルの写し (kernel32 の `CopyFileExA`・`CopyFileExW`)。規則は guest/copyex.golden。
//!
//! 進みの手続きがあれば、写し元と写し先を OVERLAPPED のハンドルで開き (手続きに渡す)、写し先を元の長さの 0 で
//! 埋めて作ってから最初の呼び出しをする。中身は最初の呼び出しの後で写し、続けて 1 MiB ごとに呼ぶ
//! (2 回目の呼び出しの時点で、写し先には全部の中身がある)。

use crate::win::kernel32::secured::{self, Doing};
use crate::win::kernel32::look::marks_of_name;
use sake_save::Save;

use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, Create, HostPath, OpenHow, Relocate, Relocation};
use crate::svc::attributes::{self, Marks};
use crate::svc::files::{Access, Opening, Share, Span, Usage};
use crate::svc::stamps::Entry;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::Flags;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::look::length_of;
use crate::win::kernel32::mapping::{USER_MAPPED_FILE, held};
use crate::win::kernel32::open::{obstacle_error, register};
use crate::win::kernel32::link::same_file;
use crate::win::kernel32::relocate::{Pair, copied, copy_error, guarded, read_pair};
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, close, notify, overlapped};

/// 関数の表。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CopyFileExA", copy_file_ex_a),
    api!(Kernel32, "CopyFileExW", copy_file_ex_w),
];

/// 進みの手続きを呼ぶ間隔。
const CHUNK: u64 = 0x10_0000;

/// COPY_FILE_FAIL_IF_EXISTS。
const FAIL_IF_EXISTS: u32 = 0x1;
/// 受け付けて、写しの結果を変えないと測った旗 (RESTARTABLE を含む)。
const TAKEN: u32 = FAIL_IF_EXISTS | 0x2 | 0x4 | 0x8 | 0x80 | 0x800 | 0x1000 | 0x2000 | 0x8000;
/// ERROR_INVALID_PARAMETER になると測った旗。
const REFUSED: u32 = 0x10 | 0x20 | 0x40 | 0x100 | 0x200 | 0x400 | 0x4000 | 0x8000_0000;

/// 進みの手続きの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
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
    from: HostPath,
    /// 写し先の道筋。
    #[save(2)]
    to: HostPath,
    /// 元の長さ。
    #[save(3)]
    total: u64,
    /// 知らせた長さ。
    #[save(4)]
    done: u64,
    /// 中身を写したか。
    #[save(5)]
    written: bool,
    /// 進みの手続きと、渡すハンドル (手続きが無ければ無し)。
    #[save(6)]
    progress: Option<Progress>,
    /// pbCancel (NULL なら 0)。
    #[save(7)]
    cancel: u32,
    /// 前から写し先が在ったか。
    #[save(8)]
    over: bool,
    /// 写す前の写し先の長さ (変化の通知のため)。
    #[save(9)]
    before: Option<u64>,
    /// 写す前の元の印。
    #[save(10)]
    source: Option<Marks>,
    /// 写す前の写し先の印。
    #[save(11)]
    target: Option<Marks>,
}

/// 進みの手続きの呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Progress {
    /// 手続き。
    #[save(1)]
    routine: u32,
    /// lpData。
    #[save(2)]
    data: u32,
    /// 元を開いたハンドル。
    #[save(3)]
    source: u32,
    /// 写し先を開いたハンドル。
    #[save(4)]
    target: u32,
    /// PROGRESS_QUIET が返った。
    #[save(5)]
    quiet: bool,
}

/// CopyFileExA と CopyFileExW の引数。
type CopyArgs = (Va, Va, Va, Va, Va, Flags);

/// # 契約
/// - 拒む: `copy_file_ex` の拒むもの
/// - 後: `copy_file_ex` の答え (名前は既定の ANSI コードページ) @test(sake::guests copyex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, CopyArgs) -> Result<Reply, End>)]
fn copy_file_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: CopyArgs) -> Result<Reply, End> {
    copy_file_ex(ctx, "CopyFileExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: CopyFileExA と同じ
/// - 後: CopyFileExA と同じ (名前は UTF-16) @test(sake::guests copyex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, CopyArgs) -> Result<Reply, End>)]
fn copy_file_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: CopyArgs) -> Result<Reply, End> {
    copy_file_ex(ctx, "CopyFileExW", Chars::Wide, args)
}

/// 写しを始める: 旗と名前を確かめ、写し先を作り、進みの手続きがあれば最初の呼び出しをする。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, CopyArgs) -> Result<Reply, End>)]
fn copy_file_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (from, to, routine, data, cancel, flags): CopyArgs) -> Result<Reply, End> {
    if flags.0 & REFUSED != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    if flags.0 & !TAKEN != 0 {
        return Err(unsupported(api, Kernel32Case::CopyFlags));
    }
    let fail = flags.0 & FAIL_IF_EXISTS != 0;
    let Pair { from, to, folded_from, folded_to } = match read_pair(ctx, api, chars, from.get(), to.get())? {
        Ok(pair) => pair,
        Err(reply) => return Ok(reply),
    };
    if same_file(ctx, &from, &to)? {
        return ctx.fail(if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION }, FALSE);
    }
    // 元は読むために開き、他の読みと削除を許す。書くハンドルがあれば書きも許す。写し先は共有せずに開き、
    // 共有できる相手がいれば読み書きを許す (guest/copyex.golden の hold)。
    let source = opening(ctx, &folded_from, Access::READ, Share { read: true, write: false, delete: true }, Share { read: true, write: true, delete: true })?;
    let target = opening(ctx, &folded_to, Access { read: true, ..Access::WRITE }, Share { read: false, write: false, delete: false }, Share { read: true, write: true, delete: false })?;
    let (Ok(source), Ok(target)) = (source, target) else {
        let error = source.err().or(target.err()).ok_or_else(|| crate::win::state("写しの共有"))?;
        return ctx.fail(error, FALSE);
    };
    let marks = marks_of_name(ctx, &folded_from);
    let marked = marks_of_name(ctx, &folded_to);
    if !fail && guarded(marked, attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if !fail && held(ctx, &folded_to).is_some() {
        return ctx.fail(USER_MAPPED_FILE, FALSE);
    }
    let over = length_of(ctx, &to).is_ok();
    let before = notify::length_before(ctx, &to)?;
    secured::require(ctx, api, &from.folded(), Doing::Read)?;
    secured::require(ctx, api, &to.folded(), Doing::PutFile)?;
    let total = match ctx.env().host.relocate(&from, &to, Relocation { how: Relocate::Reserve, replace: !fail }) {
        Ok(total) => total,
        Err(error) => {
            return match copy_error(error) {
                Some(guest) => ctx.fail(guest, FALSE),
                None => Err(End::Host(error)),
            };
        }
    };
    ctx.parts().1.files.replaced(&folded_to, total);
    let progress = if routine.get() == 0 {
        None
    } else {
        let source = handle(ctx, &from, source)?;
        let target = handle(ctx, &to, target)?;
        Some(Progress { routine: routine.get(), data: data.get(), source: source.0, target: target.0, quiet: false })
    };
    let job = Job { from, to, total, done: 0, written: false, progress, cancel: cancel.get(), over, before, source: marks, target: marked };
    match job.progress {
        Some(progress) => {
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(call(job, progress, 1))
        }
        None => advance(ctx, job, Verdict::Continue),
    }
}

/// `path` を権利 `access` で開くときの開き方。共有 `strict` が他のハンドルとぶつかれば `relaxed` を試し、
/// それもぶつかれば最後のエラー。
fn opening(ctx: &mut Ctx<'_, '_, Kernel32>, path: &crate::host::FoldedPath, access: Access, strict: Share, relaxed: Share) -> Result<Result<Opening, WinError>, End> {
    let (_, core, env) = ctx.parts();
    let files = &mut core.files;
    let strict = Opening { access, share: strict, vanishes: false };
    let relaxed = Opening { access, share: relaxed, vanishes: false };
    Ok(match files.obstacle(path, strict, &mut *env.host) {
        None => Ok(strict),
        Some(_) => match files.obstacle(path, relaxed, &mut *env.host) {
            None => Ok(relaxed),
            Some(obstacle) => Err(obstacle_error(obstacle)),
        },
    })
}

/// 進みの手続きに渡す、`path` を開いた OVERLAPPED のハンドルを作る。
fn handle(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, opening: Opening) -> Result<Handle, End> {
    let opened = ctx.env().host.open(path, OpenHow { read: true, write: opening.access.write, create: Create::Never, truncate: false }).map_err(End::Host)?;
    let handle = register(ctx, opened.file, path.folded(), opening, opened.len)?;
    overlapped::opened(ctx, handle.1)?;
    Ok(handle.0)
}

/// 進みの手続きを、理由 `reason` (1 はストリームの切り替え、0 は塊の完了) で呼ぶ。
fn call(job: Job, progress: Progress, reason: u32) -> Reply {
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
fn advance(ctx: &mut Ctx<'_, '_, Kernel32>, mut job: Job, answer: Verdict) -> Result<Reply, End> {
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
