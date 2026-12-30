//! 読み書きを出して待たせる流れ: 始め、終端の扱い、待ちが解けた後の続き。

use kome::IoId;
use sake::end::End;
use sake::host::Transfer;
use sake::svc::files::{FileKey, Length, OpenFile};
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::Handle;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Object;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{issue, whole_bytes};
use sake::win::leaf::{Finished, Reads, called, enter};
use sake::win::{Answered, Outgoing, Pending, Reply, Whole, state};
use sake_num::{Absent, OrAbsent as _};

use super::answer::answer;
use super::job::{Call, Job, Stage, Then};
use crate::imagehlp::Imagehlp;
use sake_imagehlp_core::cases::ImagehlpCase;

/// ERROR_INVALID_PARAMETER で FALSE。
pub(in crate::imagehlp) fn refused(ctx: &mut Ctx<'_, '_, Imagehlp>) -> Result<Reply, End> {
    ctx.fail(WinError::INVALID_PARAMETER, FALSE)
}

/// 開いたファイル `open` が、読むだけの呼び出し (`writes` が偽) か書き換える呼び出しに使えるか。
const fn usable(open: &OpenFile, writes: bool) -> bool {
    open.readable() && (!writes || open.writable())
}

/// ハンドル `handle` のファイル全体の読み込みを出して、呼び出し `call` を待たせる。
///
/// # 契約
/// - 拒む: 読み書き中か FILE_FLAG_OVERLAPPED のファイル、4 GiB を超えるファイルは `Unsupported`
/// - 後: ファイルでないハンドル、向きの合わないハンドル、空のファイルは ERROR_INVALID_PARAMETER。他は読み込みを出して待たせる @test(sake::guests imagecert::the_default_host_matches_windows)
pub(super) fn start(ctx: &mut Ctx<'_, '_, Imagehlp>, api: &'static str, handle: Handle, call: Call) -> Result<Reply, End> {
    let writes = matches!(call, Call::Add { .. } | Call::Remove { .. });
    let Some(Object::File(key)) = ctx.core().handles.get(handle) else { return refused(ctx) };
    let Some(open) = ctx.core().files.get(key) else { return refused(ctx) };
    if !usable(open, writes) {
        return refused(ctx);
    }
    let token = open.token();
    if open.busy() {
        return Err(unsupported(api, ImagehlpCase::ConcurrentCertificateFile));
    }
    if sake::win::kernel32::needs::async_files_mut(&mut ctx.base::<Kernel32>()).contains_key(&key) {
        return Err(unsupported(api, ImagehlpCase::OverlappedCertificateFile));
    }
    let length = ctx.core().files.length(key).ok_or(state("開いたファイルの長さが無い"))?;
    let Ok(len) = u32::try_from(length) else { return Err(unsupported(api, ImagehlpCase::HugeCertificateFile)) };
    // 空のファイルは像でない。
    if len == 0 {
        return refused(ctx);
    }
    let called = called(crate::imagehlp::TABLES, api)?;
    let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Read { file: token, offset: 0, len }), Some(key))? else {
        return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE);
    };
    ctx.dll_mut().jobs.insert(io, Job { api: called, file: key, call: Some(call), stage: Stage::Reading });
    Ok(waiting(io, key))
}

/// 要求 `io` を待たせる返事。
pub(super) const fn waiting(io: IoId, file: FileKey) -> Reply {
    Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(sake::win::api::Dll::Imagehlp), answer: None })
}

/// 要求 `io` が終端した。読みは中身を覚え、書きは長さを伸ばす。続きは [`resumed`]。
fn settled(ctx: &mut Ctx<'_, '_, Imagehlp>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let mut job = ctx.dll_mut().jobs.remove(&io).ok_or(state("続きの無い証明書の読み書き"))?;
    let api = job.api.name;
    job.stage = match job.stage {
        Stage::Reading => {
            let expected = ctx.core().files.length(file).ok_or(state("読んでいるファイルが表に無い"))?;
            let bytes = whole_bytes(outcome, expected, data)?.ok_or(unsupported(api, ImagehlpCase::CertificateIoFailed))?.to_vec();
            let (_, core, env) = ctx.parts();
            core.files.end(file, 0, None, env.host);
            Stage::Read(bytes)
        }
        Stage::Writing { length, shrink, then } => {
            let kome::IoOutcome::Done { transferred } = outcome else { return Err(unsupported(api, ImagehlpCase::CertificateIoFailed)) };
            if transferred != u64::from(length) {
                return Err(unsupported(api, ImagehlpCase::CertificateIoFailed));
            }
            let now = sake::win::kernel32::stat::file_time(&mut ctx.base::<Kernel32>());
            let (_, core, env) = ctx.parts();
            // 書いた中身はファイルの先頭から始まる。
            core.files.seek(file, 0);
            core.files.end(file, transferred, Some(now), env.host);
            Stage::Written { length, shrink, then }
        }
        Stage::Resizing { length, then } => {
            let kome::IoOutcome::Done { .. } = outcome else { return Err(unsupported(api, ImagehlpCase::CertificateIoFailed)) };
            let now = sake::win::kernel32::stat::file_time(&mut ctx.base::<Kernel32>());
            let (_, core, env) = ctx.parts();
            let written = core.files.resize(file, Length { len: u64::from(length), now });
            sake::win::kernel32::notify::written(core, env, written)?;
            core.files.end(file, 0, None, env.host);
            Stage::Written { length, shrink: false, then }
        }
        Stage::Read(_) | Stage::Written { .. } => return Err(state("終端の扱いの後の証明書の読み書き")),
    };
    ctx.dll_mut().jobs.insert(io, job);
    Ok(Answered { value: TRUE, error: WinError::SUCCESS })
}

/// 待ちが解けた後で、読んだ中身に答えるか、次の要求を出す。
fn resumed(ctx: &mut Ctx<'_, '_, Imagehlp>, io: IoId) -> Result<Option<Reply>, End> {
    let Some(job) = ctx.dll_mut().jobs.remove(&io) else { return Ok(None) };
    let Job { api, file, call, stage } = job;
    let reply = match stage {
        Stage::Read(bytes) => answer(ctx, api, file, call.ok_or(state("呼び出しの無い証明書の読み"))?, &bytes)?,
        Stage::Written { length, shrink: true, then } => {
            let token = ctx.core().files.get(file).ok_or(state("書いたファイルが表に無い"))?.token();
            let Some(next) = issue(ctx, Outgoing::Storage(Transfer::Resize { file: token, len: u64::from(length) }), Some(file))? else {
                return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE).map(Some);
            };
            ctx.dll_mut().jobs.insert(next, Job { api, file, call: None, stage: Stage::Resizing { length, then } });
            waiting(next, file)
        }
        Stage::Written { length, shrink: false, then: Then { index, kept, failed } } => {
            ctx.parts().1.files.seek(file, kept.absent(Absent::Omitted, u64::from(length)));
            if let Some((out, number)) = index
                && let Err(raised) = ctx.write_or_raise(out, &number.to_le_bytes())?
            {
                return Ok(Some(raised));
            }
            if failed { refused(ctx)? } else { ctx.fail(WinError::SUCCESS, TRUE)? }
        }
        Stage::Reading | Stage::Writing { .. } | Stage::Resizing { .. } => return Err(state("読み書きの終端の前の続き")),
    };
    Ok(Some(reply))
}

/// 読み書きの終端の続き。
pub(in crate::imagehlp) const READS: Reads = Reads {
    settled: |loans, process, at, finished| {
        let mut ctx: Ctx<'_, '_, Imagehlp> = enter(loans, process, at)?;
        settled(&mut ctx, finished)
    },
    resumed: Some(|loans, process, at, io| {
        let mut ctx: Ctx<'_, '_, Imagehlp> = enter(loans, process, at)?;
        resumed(&mut ctx, io)
    }),
    forget: |loans, win, io| {
        if let Some((imagehlp, _, _)) = <Imagehlp as sake::win::ctx::DllState>::lend(loans, win.process()) {
            imagehlp.jobs.remove(&io);
        }
        Ok(())
    },
};
