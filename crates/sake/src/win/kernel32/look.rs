//! 名前の指すファイルかディレクトリを調べる関数 (kernel32 の `GetFileAttributesA`・`GetFileAttributesW` と、GetFileAttributesExW・
//! shlwapi の PathIsDirectory・PathFileExists の元)。名前の読み方と属性の決め方は [`super::folders`] が持つ。

use crate::win::ctx::DllState;
use crate::host::FoldedPath;
use crate::svc::attributes::Marks;
use crate::svc::files::{Obstacle, Opening};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Create, HostPath, OpenHow, StorageError};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::{Chars, INVALID_FILE_ATTRIBUTES, ROOT_ATTRIBUTES, Spelled, directory_bits, file_bits, part_ending, spelled};
use crate::win::kernel32::path::{Ending, PathError};

/// 名前を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFileAttributesA", portable get_file_attributes_a),
    api!(Kernel32, "GetFileAttributesW", portable get_file_attributes_w),
];

/// # 契約
/// - 拒む: `read_path` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは FILE_ATTRIBUTE_ARCHIVE で、最後のエラーは変えない。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で INVALID_FILE_ATTRIBUTES。名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES (日本語版 Windows 実機、guest/sjispath.ja-golden の attr.*) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_file_attributes_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesA", name.get(), Chars::Ansi)
}

/// # 契約
/// - 拒む: `read_path_in` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: GetFileAttributesA と同じ (名前は UTF-16) @test(sake::guests widefiles::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_file_attributes_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name,): (Va,)) -> Result<Reply, End> {
    file_attributes(ctx, "GetFileAttributesW", name.get(), Chars::Wide)
}

/// 名前の引数を調べた結果。
pub enum Looked {
    /// 有る。
    There(Seen),
    /// 名前の誤りか、無い。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 有った名前。
pub struct Seen {
    /// 記憶域の道筋。
    pub(in crate::win) path: HostPath,
    /// ファイルかディレクトリか。
    pub(in crate::win) kind: Kind,
    /// GetFileAttributes の答え。
    pub attributes: u32,
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` の、有るものの種類と属性。
///
/// # 契約
/// - 拒む: [`spelled`] の拒むもの、`resolve` の扱わない道筋 (C: 以外のドライブの他)、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 無いドライブと、現在のディレクトリとつないで MAX_PATH を超える名前は ERROR_PATH_NOT_FOUND。根は隠し・システム・ディレクトリ、ディレクトリは [`directory_bits`]、ファイルは [`file_bits`] の属性。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、名前の誤りはそのエラー @test(sake::guests attrex::the_default_host_matches_windows) @test(sake::guests attrlong::the_default_host_matches_windows) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Looked, End>)]
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Looked, End> {
    let (path, ending) = match spelled(ctx, api, name, chars)? {
        Spelled::Name(Ok((path, ending))) => {
            let ending = part_ending(&path, ending);
            (path, ending)
        }
        Spelled::Name(Err(PathError::Guest(error))) => return Ok(Looked::Fail(error)),
        // この機械には C: しか無い (GetDriveTypeA も他のドライブを無いと答える)。長すぎる名前も途中が無いのと同じに答える。
        Spelled::Name(Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC | Kernel32Case::NameOverMaxPath))) => return Ok(Looked::Fail(WinError::PATH_NOT_FOUND)),
        Spelled::Name(Err(PathError::Unsupported(case))) => return Err(unsupported(api, case)),
        Spelled::Raise(reply) => return Ok(Looked::Raise(reply)),
    };
    if path.parts().is_empty() {
        return Ok(Looked::There(Seen { path, kind: Kind::Directory, attributes: ROOT_ATTRIBUTES }));
    }
    let kind = match kind_of(ctx, &path, ending)? {
        Ok(kind) => kind,
        Err(error) => return Ok(Looked::Fail(error)),
    };
    let marks = marks_of_name(ctx, &path.folded());
    let attributes = match kind {
        Kind::File => file_bits(marks),
        Kind::Directory => directory_bits(marks),
    };
    Ok(Looked::There(Seen { path, kind, attributes }))
}

/// A 版か W 版の GetFileAttributes。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: パイプの名前は [`crate::win::kernel32::pipe::named::look`] の答え @test(sake::guests npopen::the_default_host_matches_windows)。有れば [`look`] の属性で、最後のエラーは変えない。無いか名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES @test(the_japanese_host_matches_japanese_windows) @test(sake::guests widefiles::the_default_host_matches_windows) @test(sake::guests tmpattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, Chars) -> Result<Reply, End>)]
fn file_attributes(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Chars) -> Result<Reply, End> {
    if let Some(answer) = crate::win::kernel32::pipe::named::look(ctx, api, Va::new(name), chars)? {
        return match answer {
            Ok(attributes) => Ok(Reply::Return(attributes)),
            Err(error) => ctx.fail(error, INVALID_FILE_ATTRIBUTES),
        };
    }
    match look(ctx, api, name, chars)? {
        Looked::There(seen) => Ok(Reply::Return(seen.attributes)),
        Looked::Fail(error) => ctx.fail(error, INVALID_FILE_ATTRIBUTES),
        Looked::Raise(reply) => Ok(reply),
    }
}

/// ANSI の名前 `name` のものの種類 (GetFileAttributesA と同じ見方)。
///
/// # 契約
/// - 拒む: [`look`] の拒むものと読めない名前なら `End`
/// - 後: 根とディレクトリは `Directory`、ファイルは `File`。無いか名前が誤っていればそのエラー @test(sake::guests shdir::the_default_host_matches_windows) @test(sake::guests pathwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Kind, WinError>, End>)]
pub fn path_kind(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Result<Kind, WinError>, End> {
    match look(ctx, api, name, Chars::Ansi)? {
        Looked::There(seen) => Ok(Ok(seen.kind)),
        Looked::Fail(error) => Ok(Err(error)),
        Looked::Raise(_) => Err(crate::win::state("読めた名前が読めない")),
    }
}

/// 名前の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ファイル。
    File,
    /// ディレクトリ。
    Directory,
}

/// 記憶域で開いて、道筋 `path` がファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 拒む: 無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ファイルかディレクトリ。ファイルの名前が区切りで終われば (`ending`) ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、消えるのを待つファイルなら ERROR_ACCESS_DENIED (guest/closedel.golden の pending.name) (guest/fileattr.golden の name.trailing_slash・attr.missing*) @test(sake::guests fileattr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn kind_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, End> {
    match ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            ctx.env().host.close(opened.file);
            if ctx.core().files.vanishing(path) {
                return Ok(Err(WinError::ACCESS_DENIED));
            }
            Ok(match ending {
                Ending::Name => Ok(Kind::File),
                Ending::Separator => Err(WinError::DIRECTORY),
            })
        }
        Err(error) => refused(error).ok_or(End::Host(error)),
    }
}

/// 読むために開けなかった `error` からわかる、名前の種類か無い理由。
///
/// # 契約
/// - 拒む: 名前の有無も種類もわからない失敗は `None`
/// - 後: ディレクトリなので開けなければ `Directory`、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND @kani(refused_opens)
const fn refused(error: StorageError) -> Option<Result<Kind, WinError>> {
    match error {
        StorageError::IsDirectory => Some(Ok(Kind::Directory)),
        StorageError::NotFound => Some(Err(WinError::FILE_NOT_FOUND)),
        StorageError::PathNotFound => Some(Err(WinError::PATH_NOT_FOUND)),
        StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => None,
    }
}

/// 名前 `path` の覚えている属性 ([`crate::svc::files::Files::marks`])。
pub(super) fn marks_of_name(ctx: &mut Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> Option<Marks> {
    let (_, core, env) = ctx.parts();
    core.files.marks(path, &mut *env.host)
}

/// 名前 `path` を `opening` で開けない訳 ([`crate::svc::files::Files::obstacle`])。
pub(super) fn obstacle_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, path: &FoldedPath, opening: Opening) -> Option<Obstacle> {
    let (_, core, env) = ctx.parts();
    core.files.obstacle(path, opening, &mut *env.host)
}

/// 道筋 `path` のファイルの今の長さ (開いていれば、その長さ)。
///
/// # 契約
/// - 拒む: 開いていないファイルを記憶域で開けなければ、その失敗
/// - 後: ファイルの今の長さ @test(sake::guests filetimes::the_default_host_matches_windows) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 長さはどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<u64, StorageError>)]
pub(super) fn length_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<u64, StorageError> {
    if let Some(len) = ctx.core().files.known_length(&path.folded()) {
        return Ok(len);
    }
    let opened = ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false })?;
    ctx.env().host.close(opened.file);
    Ok(opened.len)
}

#[cfg(kani)]
mod proofs;
