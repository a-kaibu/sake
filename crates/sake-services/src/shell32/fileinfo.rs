//! ファイルの種類のアイコンと型の名前 (shell32 の `SHGetFileInfoA`)。
//!
//! Windows 実機 (guest/shdir.golden、guest/seldir.golden、guest/shinfo.golden) で測った。
//! - SHGFI_ICONLOCATION は、アイコンの在る所 `C:\Windows\system32\imageres.dll` とその番号を SHFILEINFOA に書いて 1、最後のエラーは 0。
//!   ハンドルと属性は 0、種類の名前は空。番号は、名前が在れば何でも -3 (ディレクトリのアイコン)、空の名前は -1033。
//!   SHGFI_SMALLICON と SHGFI_OPENICON と大きさ (cbFileInfo) は答えを変えない。SHGFI_USEFILEATTRIBUTES が無ければ在るディレクトリは
//!   同じ形で番号 -3 (ドライブの根は -1033)、最後のエラーはディレクトリごとのもの ([`standing`])。
//! - SHGFI_DISPLAYNAME と SHGFI_TYPENAME は、ハンドルと属性に 0、問わない方の名前に空を書き、番号は書かない。型と表示する名前の規則は
//!   [`sake_shell32_core::fileinfo::names`]。SHGFI_USEFILEATTRIBUTES が無ければ在るものの、在る名前の大文字と小文字で答える。
//! - 何も問わない呼び出し (旗なしか SHGFI_USEFILEATTRIBUTES だけ) は、ハンドル 0 と空の二つの名前を書いて 1、最後のエラーは
//!   ERROR_INVALID_PARAMETER。
//! - SHGFI_USEFILEATTRIBUTES が無く、名前のものが無ければ、SHFILEINFOA に触れずに 0 と、無い所のエラー。

use sake::end::End;
use sake_num::{Absent, OrAbsent as _};
use sake::win::portable::FileInfoAt;
use sake::guest::Va;
use sake::host::HostPath;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Ansi, DataLength, FileAttributes, Flags, TextIn};
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::kernel32::look::Kind;
use sake_kernel32::look::attributes_at;
use sake_kernel32::shellfile::{children, current, resolve};
use sake_kernel32_core::files::attributes::HIDDEN;
use sake_shell32_core::fileinfo::{names, sfgao};
pub(super) use sake_shell32_core::fileinfo::request::DIRECTORY_ICON;
use sake_shell32_core::fileinfo::request::EMPTY_ICON;
use sake_shell32_core::fileinfo::request::{Named, Query, Request, Source, request};
use sake_shell32_core::fileinfo::{Filled, Texts};
use sake::win::error::WinError;
use crate::shell32::Shell32;
use sake_shell32_core::folders::Shown;

/// ファイルの種類のアイコンの関数。
pub static APIS: [Api; 1] = [
    api!(Shell32, "SHGetFileInfoA", portable sh_get_file_info_a),
];

/// アイコンの在る所。
const LOCATION: &[u8] = b"C:\\Windows\\system32\\imageres.dll\0";
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// 関数の名前。
const API: &str = "SHGetFileInfoA";

/// Windows 実機に常にあり、利用者の消せないプログラムのディレクトリ。
const PROGRAM_FILES: &str = "Program Files (x86)";

/// 測った在るディレクトリの、C: の根からの道筋、アイコンの番号、書く最後のエラー。
const STANDING: [(&str, i32, WinError); 6] = [
    ("", EMPTY_ICON, WinError::SUCCESS),
    ("Windows", DIRECTORY_ICON, WinError::SUCCESS),
    ("Windows\\System32", DIRECTORY_ICON, WinError::SUCCESS),
    (PROGRAM_FILES, DIRECTORY_ICON, WinError::NO_TOKEN),
    ("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu", DIRECTORY_ICON, WinError::NO_TOKEN),
    ("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs", DIRECTORY_ICON, WinError::NO_TOKEN),
];

/// 名前 `name` がアイコンの在る所 (大文字と小文字を区別しない) か。
///
/// # 契約
/// - 後: `C:\\Windows\\system32\\imageres.dll` なら真 @test(sake::guests seldir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn is_location(name: &[u8]) -> bool {
    LOCATION.strip_suffix(&[0]).is_some_and(|place| place.eq_ignore_ascii_case(name))
}

/// 測った在るディレクトリ `name` の [`STANDING`] の行。
///
/// # 契約
/// - 拒む: 測っていない名前は `None`
/// - 後: 大文字と小文字を区別せずに同じ道筋の行 @test(sake::guests seldir::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8]) -> Option<(&str, i32, WinError)>)]
fn standing(name: &[u8]) -> Option<(&'static str, i32, WinError)> {
    let rest = name.strip_prefix(b"C:\\")?;
    STANDING.into_iter().find(|(path, _, _)| path.as_bytes().eq_ignore_ascii_case(rest))
}

/// `SHGetFileInfoA(名前, 属性, SHFILEINFOA, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、[`request`] の拒む呼び出し、[`answered`] の拒む名前
/// - 後: 呼び出しの種類ごとの答え。どれも [`Shown`] のフォルダーの組を覚えさせる @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests shdir::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows) @test(sake::guests shinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (TextIn<Ansi>, FileAttributes, FileInfoAt, DataLength, Flags)) -> Result<Reply, End>)]
fn sh_get_file_info_a(ctx: &mut Ctx<'_, '_, Shell32>, (path, attributes, info, _size, flags): (TextIn<Ansi>, FileAttributes, FileInfoAt, DataLength, Flags)) -> Result<Reply, End> {
    let path = path.va().get();
    let too_long = unsupported(API, Shell32Case::UnreadableFileInfoName);
    let name = abi::read_name(ctx.process(), ctx.env(), Va::new(path), MAX_PATH, too_long).or_unsupported(API, Shell32Case::UnreadableFileInfoName)?;
    let asked = request(Query { attributes: attributes.0, flags: flags.0, empty: name.is_empty() }).ok_or(unsupported(API, Shell32Case::UnmeasuredFileInfo))?;
    answered(ctx, asked, (path, &name), info)
}

/// 呼び出し `asked` の答え。名前は番地 `path` の `name`。
///
/// # 契約
/// - 拒む: SHGFI_USEFILEATTRIBUTES の無い、[`STANDING`] に無い在る名前のアイコン、[`texts_of`] の拒む名前、書けない SHFILEINFOA は `Unsupported`
/// - 後: 欄を書いて TRUE と呼び出しの種類ごとの最後のエラー。無い名前は何も書かずに FALSE と無い所のエラー
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Request, (u32, &[u8]), FileInfoAt) -> Result<Reply, End>)]
fn answered(ctx: &mut Ctx<'_, '_, Shell32>, asked: Request, (path, name): (u32, &[u8]), info: FileInfoAt) -> Result<Reply, End> {
    let at = info.at().get();
    let word = info.width();
    let (writes, error, shown) = match asked {
        Request::Location(index) => {
            let shown = if name.is_empty() { Shown::EmptyName } else { Shown::Icon };
            (Filled { index, name: LOCATION, kind: &[0] }.writes(at, word).to_vec(), WinError::SUCCESS, shown)
        }
        Request::Existing => match standing_icon(ctx, (path, name))? {
            Ok((index, error)) => {
                let shown = if error == WinError::NO_TOKEN { Shown::Localized } else { Shown::Icon };
                (Filled { index, name: LOCATION, kind: &[0] }.writes(at, word).to_vec(), error, shown)
            }
            Err(reply) => return Ok(reply),
        },
        Request::Blank => (Texts { display: b"", kind: b"", attributes: None }.writes(at, word), WinError::INVALID_PARAMETER, Shown::Icon),
        Request::NoAttributes => (Texts { display: b"", kind: b"", attributes: Some(0) }.writes(at, word), WinError::FILE_NOT_FOUND, Shown::Icon),
        Request::Named(named) => match texts_of(ctx, named, (path, name))? {
            Ok(told) => (Texts { display: &told.display, kind: &told.kind, attributes: Some(told.attributes) }.writes(at, word), WinError::SUCCESS, Shown::Icon),
            Err(reply) => return Ok(reply),
        },
        Request::ExeType => return super::exetype::exe_type(ctx, (path, name), info),
    };
    ctx.dll_mut().known.namespace.load();
    ctx.dll_mut().known.lookups.shown(shown);
    for (address, bytes) in writes {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(address), &bytes).or_unsupported(API, Shell32Case::UnwritableFileInfo)?;
    }
    ctx.set_last_error(error)?;
    Ok(Reply::Return(TRUE))
}

/// 無い名前の答え: 何も書かずに FALSE と `error`。
#[flux_rs::spec(fn(&mut Ctx<Shell32>, WinError) -> Result<Reply, End>)]
fn missing(ctx: &mut Ctx<'_, '_, Shell32>, error: WinError) -> Result<Reply, End> {
    ctx.dll_mut().known.lookups.shown(Shown::Icon);
    ctx.fail(error, FALSE)
}

/// 在るディレクトリ `name` のアイコンの番号と、書く最後のエラー。
///
/// # 契約
/// - 拒む: [`STANDING`] に無い在る名前と、途中の無い名前は `Unsupported`
/// - 後: 無い名前は [`missing`] の答え
#[flux_rs::spec(fn(&mut Ctx<Shell32>, (u32, &[u8])) -> Result<Result<(i32, WinError), Reply>, End>)]
fn standing_icon(ctx: &mut Ctx<'_, '_, Shell32>, (path, name): (u32, &[u8])) -> Result<Result<(i32, WinError), Reply>, End> {
    let found = standing(name);
    if let Some((PROGRAM_FILES, _, _)) = found {
        super::needs::present(ctx, &[PROGRAM_FILES])?;
    }
    match (super::needs::path_kind(ctx, API, path)?, found) {
        (Err(WinError::FILE_NOT_FOUND), _) => Ok(Err(missing(ctx, WinError::FILE_NOT_FOUND)?)),
        (Ok(_), Some((_, index, error))) => Ok(Ok((index, error))),
        (Err(_), _) | (Ok(_), None) => Err(unsupported(API, Shell32Case::UnmeasuredFileInfo)),
    }
}

/// 表示する名前と型の名前と属性 (問わない名前は空、問わない属性は 0)。
struct Told {
    display: Vec<u8>,
    kind: Vec<u8>,
    attributes: u32,
}

/// 名前 `name` の [`Told`]。
///
/// # 契約
/// - 拒む: 根とディレクトリの表示する名前 (属性だけのとき)、[`names::split`]・[`names::type_name`]・[`names::display_name`] の拒む名前、ASCII でない在る名前は `Unsupported`
/// - 後: 属性だけなら渡した名前から、他は在るものの名前から。空の名前は今のディレクトリ。無い名前は [`missing`] の答え
#[flux_rs::spec(fn(&mut Ctx<Shell32>, Named, (u32, &[u8])) -> Result<Result<Told, Reply>, End>)]
fn texts_of(ctx: &mut Ctx<'_, '_, Shell32>, asked: Named, (path, name): (u32, &[u8])) -> Result<Result<Told, Reply>, End> {
    let refused = || unsupported(API, Shell32Case::UnmeasuredFileInfo);
    let (found, directory) = match asked.source {
        Source::Attributes(directory) => (None, directory),
        Source::File if name.is_empty() => (Some(stored_name(ctx, b".")?), true),
        Source::File => match super::needs::path_kind(ctx, API, path)? {
            Ok(found) => (Some(stored_name(ctx, name)?), found == Kind::Directory),
            Err(error @ (WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND)) => return Ok(Err(missing(ctx, error)?)),
            Err(_) => return Err(refused()),
        },
    };
    let root = match &found {
        Some(stored) => stored.leaf.is_none(),
        None => names::is_root(name),
    };
    let attributes = match &found {
        Some(stored) if asked.attributes => shell_attributes(ctx, stored, directory)?,
        Some(_) | None => 0,
    };
    if root {
        let kind = if asked.kind { b"Local Disk".to_vec() } else { Vec::new() };
        return if asked.display { Err(refused()) } else { Ok(Ok(Told { display: Vec::new(), kind, attributes })) };
    }
    if !asked.display && !asked.kind {
        return Ok(Ok(Told { display: Vec::new(), kind: Vec::new(), attributes }));
    }
    let text = found.and_then(|stored| stored.leaf);
    let source = text.as_deref().absent(Absent::Unset, name);
    let (display, kind) = if directory {
        let display = match (asked.display, &text) {
            (false, _) => Vec::new(),
            (true, Some(stored)) => stored.clone(),
            (true, None) => return Err(refused()),
        };
        (display, b"File folder".to_vec())
    } else {
        let (leaf, extension) = names::split(source).ok_or_else(refused)?;
        let display = if asked.display { names::display_name(leaf, extension).ok_or_else(refused)?.to_vec() } else { Vec::new() };
        (display, names::type_name(extension).ok_or_else(refused)?)
    };
    Ok(Ok(Told { display, kind: if asked.kind { kind } else { Vec::new() }, attributes }))
}

/// 在るもの `stored` の SFGAO ([`sfgao`])。
///
/// # 契約
/// - 後: 根、ディレクトリ、ファイルの組 @test(sake::guests shattr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &Stored, bool) -> Result<u32, End>)]
fn shell_attributes(ctx: &mut Ctx<'_, '_, Shell32>, stored: &Stored, directory: bool) -> Result<u32, End> {
    let Some(leaf) = &stored.leaf else {
        return Ok(sfgao::root(has_folder(ctx, &stored.path)?));
    };
    if directory {
        let has = has_folder(ctx, &stored.path)?;
        Ok(sfgao::directory(attributes_at(&mut ctx.base(), &stored.path)?, has))
    } else {
        Ok(sfgao::file(leaf, attributes_at(&mut ctx.base(), &stored.path)?))
    }
}

/// ディレクトリ `dir` の中に、隠しでないフォルダー ([`sfgao::is_folder`]) が在るか。
///
/// # 契約
/// - 後: 在れば真 @test(sake::guests shattr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &HostPath) -> Result<bool, End>)]
fn has_folder(ctx: &mut Ctx<'_, '_, Shell32>, dir: &HostPath) -> Result<bool, End> {
    for (entry, kind) in children(&mut ctx.base(), dir)? {
        if sfgao::is_folder(entry.as_bytes(), kind == Kind::Directory) {
            let mut parts = dir.parts().to_vec();
            parts.push(entry);
            if attributes_at(&mut ctx.base(), &HostPath::new(parts))? & HIDDEN == 0 {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// 在るものの道筋と、ディレクトリに在るままの最後の部分 (ドライブの根は `None`)。
struct Stored {
    path: HostPath,
    leaf: Option<Vec<u8>>,
}

/// 在る名前 `name` の [`Stored`]。
///
/// # 契約
/// - 拒む: ASCII でない名前は `Unsupported`
/// - 後: 親のディレクトリの中の、大文字と小文字を区別せずに同じ名前
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[u8]) -> Result<Stored, End>)]
fn stored_name(ctx: &mut Ctx<'_, '_, Shell32>, name: &[u8]) -> Result<Stored, End> {
    let refused = || unsupported(API, Shell32Case::UnmeasuredFileInfo);
    if !name.is_ascii() {
        return Err(refused());
    }
    let units: Vec<u16> = name.iter().map(|&byte| u16::from(byte)).collect();
    let resolved = if name == b"." {
        current(&ctx.base())
    } else if names::is_root(name) {
        HostPath::new(Vec::new())
    } else {
        resolve(&mut ctx.base(), API, &units)?
    };
    let Some((last, parent)) = resolved.parts().split_last() else {
        return Ok(Stored { path: resolved, leaf: None });
    };
    let last = last.as_str().ok_or_else(refused)?.to_owned();
    for (entry, _) in children(&mut ctx.base(), &HostPath::new(parent.to_vec()))? {
        if let Some(entry) = entry.as_str().filter(|entry| entry.eq_ignore_ascii_case(&last)) {
            let leaf = Some(entry.as_bytes().to_vec());
            return Ok(Stored { path: resolved, leaf });
        }
    }
    Err(refused())
}
