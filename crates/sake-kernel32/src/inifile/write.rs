//! 初期化ファイルへ書く関数: WritePrivateProfileStringA。
//!
//! 中身の書き換え方は [`sake_kernel32_core::files::inifile::rewrite`]。答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る
//! (消すだけでも空のファイルができる)。三つとも NULL (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す
//! (Windows 実機 guest/profwrite.golden)。

use sake::win::kernel32::look::obstacle_at;
use sake::end::End;
use sake::host::{Create, HostPath, OpenHow, StorageError};
use sake::win::{Outgoing, Pending, Reply, Whole, state};
use sake::svc::files::{Access, FileKey, Opening, Share};
use sake::svc::stamps::{Entry, Pinned};
use sake::svc::watches::Kinds;
use sake::win::api::unsupported;
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::{Kernel32, notify};
use sake::win::kernel32::codepage::{ansi, wide};
use sake::win::kernel32::file::{issue, writing, Started, Unstarted, Writers, read_whole};
use crate::mapping::backed::held;
use sake::win::kernel32::stat::file_time;
use sake::win::kernel32::inifile::{Ask, Query};
use sake_kernel32_core::files::inifile::{Change, rewrite};
use crate::inifile::{case_of, read_label, read_text};
use sake::win::kernel32::inifile::write::Stage;
use sake::guest::Va;
use sake::win::error::WinError;
use sake::win::leaf::called;

/// WritePrivateProfileStringA。
///
/// # 契約
/// - 拒む: 節が NULL で鍵か値がある呼び出し、書けば読み直せなくなる名前や値、読めないか開けないファイルは `Unsupported`。kome の失敗は `End`
/// - 後: 測った規則の答え。ファイルが在って空でなければ読んでから書く @test(sake::guests profwrite::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn write_private_profile_string_a(ctx: &mut Ctx<'_, '_, Kernel32>, (section, key, value, file): (Va, Va, Va, Va)) -> Result<Reply, End> {
    if section.get() == 0 && key.get() == 0 && value.get() == 0 {
        ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
        return Ok(Reply::Return(0));
    }
    let Some(section) = read_label(ctx, API, section.get())? else { return Err(unsupported(API, Kernel32Case::ProfileNullSection)) };
    let key = read_label(ctx, API, key.get())?;
    let value = read_text(ctx, API, value.get())?;
    if section.contains(&0x5D) || key.as_ref().is_some_and(|key| key.contains(&0x3D) || matches!(key.first(), Some(0x3B | 0x5B))) || [Some(&section), key.as_ref(), value.as_ref()].into_iter().flatten().any(|text| text.iter().any(|unit| matches!(*unit, 0x0A | 0x0D))) {
        return Err(unsupported(API, Kernel32Case::ProfileUnwritableText));
    }
    let path = crate::inifile::file_path(ctx, API, file.get())?;
    let query = Query { api: called(crate::TABLES, API)?, ask: Ask::Write { section, key, value }, out: Va::new(0), code_page: ctx.core().code_page };
    let data: &[u8] = match read_whole(ctx, &path, Writers::Allowed)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().profile_reads.insert(io, query);
            ctx.dll_mut().profile_writes.insert(io, Stage::Write { path, data: Vec::new() });
            return Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Profile, answer: None }));
        }
        Ok(Started::Missing | Started::Empty) => &[],
        Err(Unstarted::NoDirectory | Unstarted::Unopenable) => return Err(unsupported(API, Kernel32Case::ProfileFileUnopenable)),
        Err(Unstarted::Shared) => return Err(unsupported(API, Kernel32Case::ProfileFileShared)),
        Err(Unstarted::TooLarge) => return Err(unsupported(API, Kernel32Case::ProfileFileTooLarge)),
        Err(Unstarted::NoResources) => return Err(unsupported(API, Kernel32Case::ProfileNoSystemResources)),
    };
    let data = contents(&query, data)?;
    put(ctx, &path, data)
}

/// 関数の名前。
pub const API: &str = "WritePrivateProfileStringA";

/// 読んだ中身 `data` に問い合わせの変更をしたバイト。
pub fn contents(query: &Query, data: &[u8]) -> Result<Vec<u8>, End> {
    let Ask::Write { section, key, value } = &query.ask else { return Err(state("書く問い合わせでない初期化ファイル")) };
    let refused = |case| unsupported(API, case);
    if data.starts_with(&[0xFF, 0xFE]) || data.starts_with(&[0xFE, 0xFF]) || data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(refused(Kernel32Case::ProfileUnicodeFile));
    }
    let text = wide(data, query.code_page).ok_or_else(|| refused(Kernel32Case::ProfileFileUnreadable))?;
    if ansi(&text, query.code_page).as_deref() != Some(data) {
        return Err(refused(Kernel32Case::ProfileFileUnreadable));
    }
    let text = rewrite(&text, Change { section, key: key.as_deref(), value: value.as_deref() }).map_err(|refusal| refused(case_of(refusal)))?;
    ansi(&text, query.code_page).ok_or_else(|| refused(Kernel32Case::CharNotIn1252))
}

/// ファイル `path` の中身を `data` に置き換える。空でなければ書き込みを出してスレッドを止め、空ならすぐ答える。
pub fn put(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, data: Vec<u8>) -> Result<Reply, End> {
    let folded = path.folded();
    let opening = Opening { access: Access::WRITE, share: Share { read: true, write: false, delete: false }, vanishes: false };
    if obstacle_at(ctx, &folded, opening).is_some() {
        return Err(unsupported(API, Kernel32Case::ProfileFileShared));
    }
    if held(ctx, &folded).is_some() {
        return Err(unsupported(API, Kernel32Case::ProfileFileShared));
    }
    let length = crate::notify::length_before(ctx, path)?;
    let opened = match ctx.env().host.open(path, OpenHow { read: false, write: true, create: Create::IfMissing, truncate: true }) {
        Ok(opened) => opened,
        Err(StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed) => {
            return Err(unsupported(API, Kernel32Case::ProfileFileUnopenable));
        }
    };
    let now = file_time(ctx);
    let (_, core, env) = ctx.parts();
    if !opened.existed {
        notify::created(core, env, &folded, Kinds::FILE_NAME, Kinds::NONE)?;
        core.files.born(folded.clone(), Entry::File, now);
    } else if let Some(length) = length {
        notify::changed(core, env, &folded, crate::notify::emptied(length))?;
        core.files.wrote(&folded, now, Pinned::default());
    }
    let token = opened.file;
    let key: FileKey = core.files.insert(token, folded, opening, opened.len);
    if data.is_empty() {
        core.files.finish_reading(key, 0, env.host);
        return Ok(Reply::Return(1));
    }
    let transfer = writing(ctx, (key, token), 0, sake::host::Payload::new(data))?;
    let Some(io) = issue(ctx, Outgoing::Storage(transfer), Some(key))? else { return Err(unsupported(API, Kernel32Case::ProfileNoSystemResources)) };
    ctx.dll_mut().profile_writes.insert(io, Stage::Done);
    Ok(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Profile, answer: None }))
}

/// 読みか書きの終端の後の続き。読んだ中身から作った中身を書き、書き終えたら 1 を返す。読みの問い合わせなら `None`。
///
/// # 契約
/// - 拒む: `put` の拒むものは `Unsupported`。kome の失敗は `End`
/// - 後: 書く続きの答え @test(sake::guests profwrite::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, kome::IoId) -> Result<Option<Reply>, End>)]
pub(crate) fn resumed(ctx: &mut Ctx<'_, '_, Kernel32>, io: kome::IoId) -> Result<Option<Reply>, End> {
    match ctx.dll_mut().profile_writes.remove(&io) {
        Some(Stage::Write { path, data }) => put(ctx, &path, data).map(Some),
        Some(Stage::Done) => Ok(Some(Reply::Return(1))),
        None => Ok(None),
    }
}
