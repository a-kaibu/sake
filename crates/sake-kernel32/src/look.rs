//! 名前の指すファイルかディレクトリを調べる関数の口。処理は [`sake_winfiles::looking`] にある。

use sake::win::step;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::guest::Va;
use sake::host::{Create, HostPath, OpenHow, StorageError};
use sake::win::api::{Api, api};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::looking::looking;
use sake::win::kernel32::path::Ending;
use sake::win::kernel32::look::Kind;
use sake_winfiles::looking::{self as looked, get_file_attributes_a, get_file_attributes_w};
use sake_winfiles::spelled;
pub use sake_winfiles::looking::Seen;

use sake::win::encoding::Encoding;

/// 名前を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFileAttributesA", pure(looking) get_file_attributes_a),
    api!(Kernel32, "GetFileAttributesW", pure(looking) get_file_attributes_w),
];

/// 名前の引数を調べた結果。
pub enum Looked {
    /// 有る。
    There(Seen),
    /// 名前の誤りか、無い。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` の、有るものの種類と属性 ([`looked::look`])。
///
/// # Errors
/// [`looked::look`] の拒むもの。
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32, chars: Encoding) -> Result<Looked, End> {
    match looked::look(looking(ctx), Va::new(name), chars) {
        Ok(Ok(seen)) => Ok(Looked::There(seen)),
        Ok(Err(error)) => Ok(Looked::Fail(error)),
        Err(halt) => step::halted(api, ctx.at(), halt).map(Looked::Raise),
    }
}

/// ANSI の名前 `name` のものの種類 (GetFileAttributesA と同じ見方)。
///
/// # 契約
/// - 拒む: [`look`] の拒むものと読めない名前なら `End`
/// - 後: 根とディレクトリは `Directory`、ファイルは `File`。無いか名前が誤っていればそのエラー @test(sake::guests shdir::the_default_host_matches_windows) @test(sake::guests pathwrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32) -> Result<Result<Kind, WinError>, End>)]
pub fn path_kind(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: u32) -> Result<Result<Kind, WinError>, End> {
    match look(ctx, api, name, Encoding::Ansi)? {
        Looked::There(seen) => Ok(Ok(seen.kind)),
        Looked::Fail(error) => Ok(Err(error)),
        Looked::Raise(_) => Err(sake::win::state("読めた名前が読めない")),
    }
}

/// 在る道筋 `path` のものの属性 (GetFileAttributes の立つ所)。
///
/// # 契約
/// - 拒む: 記憶域の失敗と、無い道筋は `End`
/// - 後: 覚えた印を含む属性 @test(sake::guests shattr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
pub fn attributes_at(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<u32, End> {
    let units = crate::shellfile::full_name(path);
    match spelled::attributes(looking(ctx), &units) {
        Ok(Ok(bits)) => Ok(bits),
        Ok(Err(_)) => Err(sake::win::state("並べた名前が無い")),
        Err(halt) => Err(sake::win::step::ended("GetFileAttributes", halt)),
    }
}

/// 記憶域で開いて、道筋 `path` がファイルかディレクトリかを調べる ([`sake::win::kernel32::look::kind_of`])。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::look::kind_of`] の拒むもの
/// - 後: その答え @test(sake::guests fileattr::the_default_host_matches_windows)
pub fn kind_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, End> {
    match sake::win::kernel32::look::kind_of(ctx, path, ending) {
        Ok(found) => Ok(found),
        Err(halt) => Err(sake::win::step::ended("GetFileAttributes", halt)),
    }
}

/// 道筋 `path` のファイルの今の長さ (開いていれば、その長さ)。
///
/// # 契約
/// - 拒む: 開いていないファイルを記憶域で開けなければ、その失敗
/// - 後: ファイルの今の長さ @test(sake::guests filetimes::the_default_host_matches_windows) @test(sake::guests attrex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &HostPath) -> Result<u64, StorageError>)]
pub(super) fn length_of(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> Result<u64, StorageError> {
    if let Some(len) = ctx.core().files.known_length(&path.folded()) {
        return Ok(len);
    }
    let opened = ctx.env().host.open(path, OpenHow { read: true, write: false, create: Create::Never, truncate: false })?;
    ctx.env().host.close(opened.file);
    Ok(opened.len)
}
