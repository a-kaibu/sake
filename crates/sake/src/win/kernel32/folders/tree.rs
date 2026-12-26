//! 途中ごとディレクトリを作る shell32 の関数が頼むこと: ゲストの名前を UTF-16 で読み、ディレクトリを一つずつ作る。
//! 作る順の組み立ては `sake-shell32-core` の `mkdir`。規則は guest/shmkdir.golden。

use crate::end::End;
use crate::guest::Va;
use crate::host::ListedKind;
use crate::win::abi::{self, Guest};
use crate::win::kernel32::folders::{ROOT_ATTRIBUTES, directory_bits, file_bits, part_ending};
use crate::win::kernel32::look::{Kind, kind_of, marks_of_name};
use crate::host::{Change, HostPath, StorageError};
use crate::svc::stamps::Entry;
use crate::svc::watches::Kinds;
use crate::text::Wide;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::folders::{Chars, guest_error, read_name, read_name_units, security};
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{PathError, decode, ending_of, ntfs_order, resolve_wide, search_units};
use crate::win::kernel32::stat::file_time;
use crate::win::kernel32::{Kernel32, notify};

/// ディレクトリを作れる道筋の長さの上限 (これ以上は ERROR_FILENAME_EXCED_RANGE、guest/shmkdir.golden)。
const LONGEST: usize = 248;
/// [`read_long_units`] が読む名前の長さの上限 (UNICODE_STRING の文字の数)。
const LONGEST_NAME: usize = 32767;

/// 名前 `name` の単位を読む (終わりの 0 を含めない)。A 版は既定の ANSI コードページで読む。
///
/// # 契約
/// - 拒む: NULL と MAX_PATH を超える名前、読めない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の単位。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Result<Vec<u16>, Reply>, End>)]
pub fn read_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Result<Vec<u16>, Reply>, End> {
    let at = ctx.at();
    Ok(match chars {
        Chars::Ansi => match read_name(ctx.process(), ctx.env(), at, api, name)? {
            Ok(bytes) => match decode(&bytes, name_page(ctx)) {
                Ok(units) => Ok(units),
                Err(error) => return Err(refused(api, error)),
            },
            Err(reply) => Err(reply),
        },
        Chars::Wide => match read_name_units(ctx, api, name)? {
            Ok(text) => Ok(text.units().to_vec()),
            Err(reply) => Err(reply),
        },
    })
}

/// 扱わない名前の形の `End`。
pub(in crate::win) fn refused(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => unsupported(api, Kernel32Case::PathWithoutName),
    }
}

/// セキュリティ属性 `security` (番地) が記述子の無いものか確かめる。
///
/// # 契約
/// - 拒む: [`security::plain_security`] の拒むもの
/// - 後: NULL か記述子の無い属性なら `Ok(())` @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述子の欄を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<(), End>)]
pub fn check_security(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, security: u32) -> Result<(), End> {
    security::plain_security(ctx, api, security)
}

/// A 版の関数 `api` の、MAX_PATH より長くてもよい名前を読んで単位にする (imagehlp の道筋を扱う関数)。
///
/// # 契約
/// - 拒む: 32767 バイトを超える名前と、読めない文字なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前の単位。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::guests treefind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Vec<u16>, Reply>, End>)]
pub fn read_long_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Result<Vec<u16>, Reply>, End> {
    let at = ctx.at();
    let bytes = match abi::read_name(ctx.process(), ctx.env(), Va::new(name), LONGEST_NAME, unsupported(api, Kernel32Case::NameOverMaxPath)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    match decode(&bytes, name_page(ctx)) {
        Ok(units) => Ok(Ok(units)),
        Err(error) => Err(refused(api, error)),
    }
}

/// 単位の名前 `units` のものの属性 (GetFileAttributes と同じ見方)。
///
/// # 契約
/// - 拒む: 扱わない形の名前と、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 根は根の属性、有るものはその属性。無いか名前の誤りはそのエラー (C: 以外のドライブは ERROR_PATH_NOT_FOUND) @test(sake::guests treefind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 単位はどの値でも (解釈するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u16]) -> Result<Result<u32, WinError>, End>)]
pub fn attributes_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<Result<u32, WinError>, End> {
    let path = match resolve_wide(&Wide::new(units.to_vec()), &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return Ok(Err(error)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath)) if !verbatim(units) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(error @ PathError::Unsupported(_)) => return Err(refused(api, error)),
    };
    if path.parts().is_empty() {
        return Ok(Ok(ROOT_ATTRIBUTES));
    }
    let ending = part_ending(&path, ending_of(units));
    let kind = match kind_of(ctx, &path, ending)? {
        Ok(kind) => kind,
        Err(error) => return Ok(Err(error)),
    };
    let marks = marks_of_name(ctx, &path.folded());
    Ok(Ok(match kind {
        Kind::File => file_bits(marks),
        Kind::Directory => directory_bits(marks),
    }))
}

/// ディレクトリ `dir` (空か区切りで終わる単位) の中身を、長さ `name` の名前を `dir` につないで FindFirstFile するのと同じ
/// 見方で名前の順に並べる (`.` と `..` は無い)。
///
/// # 契約
/// - 拒む: 扱わない形の名前と、記憶域の他の失敗なら `End`
/// - 後: 名前とディレクトリかの並び。無いディレクトリと、つないだ道筋が MAX_PATH を超えるものは ERROR_PATH_NOT_FOUND、ファイルなら ERROR_DIRECTORY @test(sake::guests treefind::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 単位はどの値でも (解釈するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u16], usize) -> Result<Result<Vec<(Vec<u16>, bool)>, WinError>, End>)]
pub fn list_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, dir: &[u16], name: usize) -> Result<Result<Vec<(Vec<u16>, bool)>, WinError>, End> {
    let mut pattern = dir.to_vec();
    pattern.resize(dir.len().saturating_add(name.max(1)), u16::from(b'x'));
    let search = match search_units(&pattern, &ctx.dll().current_dir) {
        Ok(search) => search,
        Err(PathError::Guest(error)) => return Ok(Err(error)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(error @ PathError::Unsupported(_)) => return Err(refused(api, error)),
    };
    let mut listed = match ctx.env().host.list(&search.dir) {
        Ok(listed) => listed,
        Err(StorageError::NotFound | StorageError::PathNotFound) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(StorageError::NotDirectory) => return Ok(Err(WinError::DIRECTORY)),
        Err(error @ (StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => return Err(End::Host(error)),
    };
    listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
    let mut entries = Vec::with_capacity(listed.len());
    for entry in listed {
        let directory = match entry.kind {
            ListedKind::Directory => true,
            ListedKind::File { .. } => false,
        };
        entries.push((entry.name.to_units(), directory));
    }
    Ok(Ok(entries))
}

/// 単位の名前 `units` のディレクトリを一つ作り、そのエラー (作れば成功) を答える。
///
/// # 契約
/// - 拒む: 扱わない形の名前と根は `api` の `Unsupported`
/// - 後: 名前の失敗はそのエラー、道筋が 248 単位以上なら ERROR_FILENAME_EXCED_RANGE、在れば ERROR_ALREADY_EXISTS
///   @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変化の通知の途中で止まる
///
/// 篩型で絞らない: 単位はどの値でも (解釈するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &[u16]) -> Result<WinError, End>)]
pub fn create_directory_units(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, units: &[u16]) -> Result<WinError, End> {
    let path = match resolve_wide(&Wide::new(units.to_vec()), &ctx.dll().current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(error)) => return Ok(error),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return Ok(WinError::PATH_NOT_FOUND),
        Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath)) if !verbatim(units) => return Ok(WinError::PATH_NOT_FOUND),
        Err(error @ PathError::Unsupported(_)) => return Err(refused(api, error)),
    };
    if path.parts().is_empty() {
        return Err(unsupported(api, Kernel32Case::PathWithoutName));
    }
    if too_long_to_create(&path) {
        return Ok(WinError::FILENAME_EXCED_RANGE);
    }
    match ctx.env().host.change(&path, Change::CreateDirectory) {
        Ok(()) => {
            let folded = path.folded();
            let now = file_time(ctx);
            let (_, core, env) = ctx.parts();
            core.files.born(folded.clone(), Entry::Directory, now);
            notify::created(core, env, &folded, Kinds::DIR_NAME, Kinds::NONE)?;
            Ok(WinError::SUCCESS)
        }
        Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => {
            guest_error(Change::CreateDirectory, error).ok_or(End::Host(error))
        }
    }
}

/// 正規化を省かせる `\\?\` で始まる名前か (MAX_PATH の決まりが掛からない)。
fn verbatim(units: &[u16]) -> bool {
    units.starts_with(&[0x5C, 0x5C, 0x3F, 0x5C])
}

/// 道筋 `path` がディレクトリを作るには長すぎるか (CreateDirectory の類は ERROR_FILENAME_EXCED_RANGE)。
pub(super) fn too_long_to_create(path: &HostPath) -> bool {
    full_length(path) >= LONGEST
}

/// ドライブから書いた道筋 `path` の単位の数 (`C:` と、部分ごとの区切りと名前)。
fn full_length(path: &HostPath) -> usize {
    path.parts().iter().fold(2, |length: usize, part| length.saturating_add(1).saturating_add(part.to_units().len()))
}
