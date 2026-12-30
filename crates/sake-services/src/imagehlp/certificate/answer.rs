//! 読んだ中身への答えと、書き換えた中身の書き込み。

use sake::end::End;
use sake::guest::host_len;
use sake::svc::files::FileKey;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::file::{issue, writing};
use sake::win::{Outgoing, Reply, state};
use sake_imagehlp_core::cert::{COPIED, Enumerated, Image, Removed, Unmeasured, Wanted};

use super::flow::{refused, waiting};
use super::job::{Call, Job, Stage, Then};
use crate::imagehlp::Imagehlp;
use sake_imagehlp_core::cases::ImagehlpCase;

/// ファイルの全体 `bytes` に、呼び出し `call` の答えを出す。
///
/// # 契約
/// - 拒む: 測っていない型と表は `Unsupported`
/// - 後: 像でなければ ERROR_INVALID_PARAMETER。他は呼び出しの答え @test(sake::guests imagecert::the_default_host_matches_windows) @test(sake::guests imagecerttail::the_default_host_matches_windows)
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Imagehlp>, api: &'static Api, file: FileKey, call: Call, bytes: &[u8]) -> Result<Reply, End> {
    let name = api.name;
    if let Call::Digest { level, sink, handle } = call {
        return crate::imagehlp::digest::begin(ctx, bytes, level, sink, handle);
    }
    let Some(image) = Image::open(bytes) else { return refused(ctx) };
    match call {
        Call::Header { index, out } => {
            let Some(entry) = image.entry(index) else { return refused(ctx) };
            let copied = bytes.get(entry.at..).and_then(|rest| rest.get(..COPIED)).ok_or(state("項目が像の外"))?;
            if let Err(raised) = ctx.write_or_raise(out, copied)? {
                return Ok(raised);
            }
            ctx.fail(WinError::SUCCESS, TRUE)
        }
        Call::Data { index, out, length } => {
            let room = match ctx.read_or_raise::<[u8; 4]>(length)? {
                Ok(room) => u32::from_le_bytes(room),
                Err(raised) => return Ok(raised),
            };
            let Some(entry) = image.entry(index) else { return refused(ctx) };
            if out.get() == 0 || room < entry.length {
                if let Err(raised) = ctx.write_or_raise(length, &entry.length.to_le_bytes())? {
                    return Ok(raised);
                }
                return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
            }
            let copied = bytes.get(entry.at..).and_then(|rest| rest.get(..host_len(entry.length))).ok_or(state("項目が像の外"))?;
            if let Err(raised) = ctx.write_or_raise(out, copied)? {
                return Ok(raised);
            }
            ctx.fail(WinError::SUCCESS, TRUE)
        }
        Call::Enumerate { kind, count, indices, room } => {
            let wanted = Wanted::of(kind).map_err(|_| unsupported(name, ImagehlpCase::CertificateType))?;
            let (listed, number, failure) = match image.enumerate(wanted) {
                Enumerated::Counted(listed) => {
                    let number = u32::try_from(listed.len()).map_err(|_| state("32 ビットに収まらない数"))?;
                    (listed, Some(number), None)
                }
                Enumerated::Broken(listed) => (listed, Some(0), Some(WinError::INVALID_PARAMETER)),
                Enumerated::Trailing => (Vec::new(), None, Some(WinError::BAD_EXE_FORMAT)),
                Enumerated::Refused => (Vec::new(), None, Some(WinError::INVALID_PARAMETER)),
            };
            if indices.get() != 0 {
                let mut out = Vec::new();
                for index in listed.iter().take(host_len(room)) {
                    out.extend_from_slice(&index.to_le_bytes());
                }
                if let Err(raised) = ctx.write_or_raise(indices, &out)? {
                    return Ok(raised);
                }
            }
            if let Some(number) = number
                && let Err(raised) = ctx.write_or_raise(count, &number.to_le_bytes())?
            {
                return Ok(raised);
            }
            match failure {
                Some(error) => ctx.fail(error, FALSE),
                None => ctx.fail(WinError::SUCCESS, TRUE),
            }
        }
        Call::Add { certificate, index } => {
            let added = image.add(&certificate).map_err(|case| unsupported(name, named(case)))?;
            let kept = (!added.done).then(|| position(ctx, file)).transpose()?;
            write(ctx, api, file, added.file, bytes.len(), Then { index: Some((index, added.index)), kept, failed: !added.done })
        }
        Call::Remove { index } => match image.remove(index).map_err(|case| unsupported(name, named(case)))? {
            Removed::Done(rewritten) => write(ctx, api, file, rewritten, bytes.len(), Then { index: None, kept: None, failed: false }),
            Removed::Kept(resealed) => {
                let kept = Some(position(ctx, file)?);
                write(ctx, api, file, resealed, bytes.len(), Then { index: None, kept, failed: false })
            }
            Removed::Refused(Some(resealed)) => {
                let kept = Some(position(ctx, file)?);
                write(ctx, api, file, resealed, bytes.len(), Then { index: None, kept, failed: true })
            }
            Removed::Refused(None) => refused(ctx),
        },
        Call::Digest { .. } => Err(state("像を開いた後の署名の対象")),
    }
}

/// ファイル `file` の今の位置。
fn position(ctx: &Ctx<'_, '_, Imagehlp>, file: FileKey) -> Result<u64, End> {
    Ok(ctx.core().files.get(file).ok_or(state("ハンドルの指すファイルが無い"))?.position())
}

/// 測っていない使い方の名前。
const fn named(case: Unmeasured) -> ImagehlpCase {
    match case {
        Unmeasured::AddBeyondFile => ImagehlpCase::TableBeyondFile,
        Unmeasured::Checksum => ImagehlpCase::OddHeaderAndLength,
        Unmeasured::Size => ImagehlpCase::HugeCertificateFile,
        Unmeasured::Type => ImagehlpCase::CertificateType,
    }
}

/// 新しい中身 `rewritten` をファイルに書く。`before` より短ければ、書いた後で長さを切る。
fn write(ctx: &mut Ctx<'_, '_, Imagehlp>, api: &'static Api, file: FileKey, rewritten: Vec<u8>, before: usize, then: Then) -> Result<Reply, End> {
    let name = api.name;
    let shrink = rewritten.len() < before;
    let length = u32::try_from(rewritten.len()).map_err(|_| unsupported(name, ImagehlpCase::HugeCertificateFile))?;
    let token = ctx.core().files.get(file).ok_or(state("書くファイルが表に無い"))?.token();
    let path = ctx.core().files.path(file).cloned().ok_or(state("書くファイルの道筋が無い"))?;
    if shrink && sake_kernel32::mapping::backed::held(&ctx.base::<Kernel32>(), &path).is_some() {
        return Err(unsupported(name, ImagehlpCase::MappedCertificateShrink));
    }
    let transfer = writing(&mut ctx.base::<Kernel32>(), (file, token), 0, sake::host::Payload::new(rewritten))?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(file))? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, FALSE) };
    ctx.dll_mut().jobs.insert(io, Job { api, file, call: None, stage: Stage::Writing { length, shrink, then } });
    Ok(waiting(io, file))
}
