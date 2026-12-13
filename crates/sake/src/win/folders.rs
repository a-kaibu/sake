//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA`) と、名前を調べる関数 (`GetFileAttributesA`・`GetFullPathNameA`)、現在のディレクトリ
//! (`GetCurrentDirectoryA`・`SetCurrentDirectoryA`)。
//!
//! 名前は `CreateFileA` と同じく [`super::path::resolve`] で記憶域の道筋にし、変更は記憶域
//! ([`crate::host::Storage::change`]) に任せる。記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う
//! (guest/folders.golden)。

use super::api::{Api, At, FALSE, TRUE, api, unsupported};
use super::error::WinError;
use super::api::write_guest;
use super::path::{PathError, current_name, full_name, resolve, resolve_wide};
use super::{Env, Reply, Windows, access_violation, state};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, Create, HostPath, OpenHow, StorageError};

/// ディレクトリとファイルを作る・消す関数と、名前を調べる関数。
pub static APIS: [Api; 10] = [
    api!("kernel32", "CreateDirectoryA", create_directory_a, 2),
    api!("kernel32", "CreateDirectoryW", create_directory_w, 2),
    api!("kernel32", "RemoveDirectoryA", remove_directory_a, 1),
    api!("kernel32", "DeleteFileA", delete_file_a, 1),
    api!("kernel32", "GetFileAttributesA", get_file_attributes_a, 1),
    api!("kernel32", "GetFileAttributesW", get_file_attributes_w, 1),
    api!("kernel32", "GetFullPathNameA", get_full_path_name_a, 4),
    api!("kernel32", "GetCurrentDirectoryA", get_current_directory_a, 2),
    api!("kernel32", "SetCurrentDirectoryA", set_current_directory_a, 1),
    api!("kernel32", "GetWindowsDirectoryA", get_windows_directory_a, 2),
];

/// Windows のディレクトリの名前 (`C:\\Windows`、CI の Windows 実機と同じ、guest/windir.golden)。
const WINDOWS: &str = "Windows";
/// Windows のディレクトリの下の一時のディレクトリの名前。
const TEMP: &str = "Temp";

/// 起動のときに C: にあるディレクトリ (記憶域の根からの部分): Windows のディレクトリと、その下の一時の
/// ディレクトリ (Windows 実機には常にある。guest/windir.golden の attr.*)。NScripter は Windows の
/// ディレクトリに "\\temp\\" を足した所に一時のディレクトリを作り、作れるまで待ち続ける。
const SYSTEM_DIRS: [&[&str]; 2] = [&[WINDOWS], &[WINDOWS, TEMP]];

/// Windows のディレクトリと一時のディレクトリを、無ければ記憶域に作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域に `C:\\Windows` と `C:\\Windows\\Temp` がある (同じ名前のファイルがあればそのまま) @test(sake::windir windir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中まで作って止まる
pub(super) fn system_directories(env: &mut Env<'_>) -> Result<(), End> {
    for parts in SYSTEM_DIRS {
        let path = HostPath::new(parts.iter().map(|part| (*part).to_owned()).collect());
        match env.host.change(&path, Change::CreateDirectory) {
            Ok(()) | Err(StorageError::AlreadyExists) => {}
            Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
        }
    }
    Ok(())
}

/// ディレクトリの属性。
pub(super) const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// ファイルの属性。sake の記憶域は属性を持たないので、どのファイルも Windows で新しく作ったファイルと同じ
/// 属性 (アーカイブ) にする。
pub(super) const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x20;
/// 根 (C:\) の属性: 隠し・システム・ディレクトリ (guest/widefiles.golden の attr.root・attr.root_a)。
const ROOT_ATTRIBUTES: u32 = FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_DIRECTORY;
/// FILE_ATTRIBUTE_HIDDEN。
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
/// FILE_ATTRIBUTE_SYSTEM。
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
/// 属性を得られなかった。
const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

/// 記憶域の変更の失敗を、その変更をする関数の Windows のエラーにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: その変更では起きない失敗と `Failed` は `None` (実行を止める)
/// - 後: CreateDirectoryA は既にあれば ERROR_ALREADY_EXISTS。RemoveDirectoryA は空でなければ ERROR_DIR_NOT_EMPTY、ファイルなら ERROR_DIRECTORY。DeleteFileA はディレクトリなら ERROR_ACCESS_DENIED。どれも、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、拒まれれば ERROR_ACCESS_DENIED @test(sake::folders folders::the_default_host_matches_windows)
const fn guest_error(change: Change, error: StorageError) -> Option<WinError> {
    match (change, error) {
        (_, StorageError::NotFound) => Some(WinError::FILE_NOT_FOUND),
        (_, StorageError::PathNotFound) => Some(WinError::PATH_NOT_FOUND),
        (_, StorageError::AccessDenied) | (Change::RemoveFile, StorageError::IsDirectory) => Some(WinError::ACCESS_DENIED),
        (Change::CreateDirectory, StorageError::AlreadyExists) => Some(WinError::ALREADY_EXISTS),
        (Change::RemoveDirectory, StorageError::NotEmpty) => Some(WinError::DIR_NOT_EMPTY),
        (Change::RemoveDirectory, StorageError::NotDirectory) => Some(WinError::DIRECTORY),
        (Change::CreateDirectory | Change::RemoveDirectory, StorageError::IsDirectory)
        | (Change::RemoveDirectory | Change::RemoveFile, StorageError::AlreadyExists)
        | (Change::CreateDirectory | Change::RemoveFile, StorageError::NotEmpty | StorageError::NotDirectory)
        | (_, StorageError::Failed) => None,
    }
}

/// ゲストの名前を読んで記憶域の道筋にした結果。
pub(crate) enum Named {
    /// 記憶域の根からの道筋。
    Path(HostPath),
    /// ゲストへ返すエラー。
    Fail(WinError),
    /// 名前を読めなかったときの access violation の答え。
    Raise(Reply),
}

/// 名前の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chars {
    /// 既定の ANSI コードページのバイト (A 版の関数)。
    Ansi,
    /// UTF-16 (W 版の関数)。
    Wide,
}

/// A 版か W 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL の名前、MAX_PATH を超える名前、対にならないサロゲート、`resolve` の扱わない道筋なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 道筋。`resolve` の拒む名前はそのエラーの `Fail`、読めなければ呼び出し元のスレッドの access violation の `Raise` @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
pub(crate) fn read_path_in(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, chars: Chars) -> Result<Named, End> {
    if chars == Chars::Ansi {
        return read_path(win, env, at, api, name);
    }
    if name == 0 {
        // NULL の名前はファイルの関数では空の名前と同じく ERROR_PATH_NOT_FOUND (guest/pathcases.golden
        // の attr.null — 実機はクラッシュしない)。
        return Ok(Named::Fail(WinError::PATH_NOT_FOUND));
    }
    let mut units = Vec::new();
    loop {
        let offset = u32::try_from(units.len().saturating_mul(2)).unwrap_or(u32::MAX);
        let mut pair = [0u8; 2];
        if let Err(fault) = env.mem(win.process, |mem| mem.read(Va::new(name.wrapping_add(offset)), &mut pair))? {
            return Ok(Named::Raise(Reply::Raise(access_violation(at.eip, fault))));
        }
        let unit = u16::from_le_bytes(pair);
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let text = String::from_utf16(&units).map_err(|_| unsupported(api, "対にならないサロゲート"))?;
    match resolve_wide(&text, &win.current_dir) {
        Ok(path) => Ok(Named::Path(path)),
        Err(PathError::Guest(error)) => Ok(Named::Fail(error)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// ANSI 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL の名前、MAX_PATH を超える名前、`resolve` の扱わない道筋なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 道筋。`resolve` の拒む名前はそのエラーの `Fail`、読めなければ呼び出し元のスレッドの access violation の `Raise` @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
pub(crate) fn read_path(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Named, End> {
    let text = match read_name(win, env, at, api, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(Named::Raise(reply)),
    };
    match resolve(&text, win.code_page, &win.current_dir) {
        Ok(path) => Ok(Named::Path(path)),
        Err(PathError::Guest(error)) => Ok(Named::Fail(error)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// ANSI 版のファイルの関数 `api` の名前の引数 `name` のバイト (終わりの 0 を含めない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL の名前、MAX_PATH を超える名前なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 名前のバイト。読めなければ呼び出し元のスレッドの access violation の答え @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — kome の失敗
pub(crate) fn read_name(win: &Windows, env: &mut Env<'_>, at: At, _api: &'static str, name: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if name == 0 {
        // NULL の名前は空の名前と同じく ERROR_PATH_NOT_FOUND (guest/pathcases.golden の attr.null・
        // create.null・delete.null・find.null — 実機はクラッシュしない)。SetCurrentDirectoryA は
        // ERROR_INVALID_PARAMETER と違うので、そちらは呼び出し元で扱う。
        return Ok(Ok(Vec::new()));
    }
    // 長さの会計は解決の中で行う (resolve の check_length — guest/pathcases.golden の abs_*)。
    // 読みは終わりの 0 まで素直に読む。読めなければ例外になる。
    match env.mem(win.process, |mem| mem.read_c_string(Va::new(name), usize::MAX))? {
        Ok(Some(text)) => Ok(Ok(text)),
        Ok(None) => Ok(Ok(Vec::new())),
        // 名前の変換は呼び出し元のスレッドの中で行うので、読めなければ例外になる。
        Err(fault) => Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
    }
}

/// 名前 `name` の道筋を `change` で変える。
///
/// # 契約
/// - 前: なし
/// - 拒む: `read_path` の拒むもの、名前の無い道筋 (根や `.`)、現在のディレクトリを消すこと、FILE_SHARE_DELETE で開いているファイルを消すこと、`guest_error` の写さない記憶域の失敗なら `End`
/// - 後: 名前と記憶域の失敗は Windows と同じ最後のエラーで FALSE。FILE_SHARE_DELETE の無いハンドルで開いているファイルを消すなら ERROR_SHARING_VIOLATION で FALSE。他は変えて TRUE (最後のエラーは変えない) @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、開いているファイルを確かめてから記憶域で変える
fn change(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, chars: Chars, change: Change) -> Result<Reply, End> {
    let path = match read_path_in(win, env, at, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return win.fail(env, at.thread, error, FALSE),
        Named::Raise(reply) => return Ok(reply),
    };
    if path.parts().is_empty() {
        // 名前の無い道筋は根か現在のディレクトリ — CreateDirectory では既にあるので
        // ERROR_ALREADY_EXISTS (guest/pathcases.golden の mkdir.dot・mkdir.root)。
        // RemoveDirectory も DeleteFile も ERROR_ACCESS_DENIED (membad プローブの rmdir.root・delfile.dot/root)。
        if matches!(change, Change::CreateDirectory) {
            return win.fail(env, at.thread, WinError::ALREADY_EXISTS, FALSE);
        }
        // 根と、現在のディレクトリが根のときの `.` は区別できない (部分の並びがどちらも空) —
        // 根の規則 (rmdir.root) に倣う。深い現在のディレクトリの `.` は部分が空でないので次の枝へ行く。
        return win.fail(env, at.thread, WinError::ACCESS_DENIED, FALSE);
    }
    // 実機: 現在のディレクトリを消すのは ERROR_SHARING_VIOLATION (membad プローブの rmdir.dot — 道筋は違えど同じ場所)。
    if matches!(change, Change::RemoveDirectory) && path.folded() == win.current_dir.folded() {
        return win.fail(env, at.thread, WinError::SHARING_VIOLATION, FALSE);
    }
    if matches!(change, Change::RemoveFile) {
        let shares = win.files.shares(&path.folded());
        if shares.iter().any(|share| !share.delete) {
            return win.fail(env, at.thread, WinError::SHARING_VIOLATION, FALSE);
        }
        if !shares.is_empty() {
            return Err(unsupported(api, "FILE_SHARE_DELETE で開いているファイル"));
        }
    }
    match env.host.change(&path, change) {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(error) => match guest_error(change, error) {
            Some(guest) => win.fail(env, at.thread, guest, FALSE),
            None => Err(End::Host(error)),
        },
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性の指定と、`change` の拒むもの
/// - 後: `change` の CreateDirectory の答え @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn create_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, security]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateDirectoryA";
    // 実機はセキュリティ属性を受け付けて作る (membad プローブの secattr.valid)。属性は無視する。
    let _ = security;
    change(win, env, at, API, name, Chars::Ansi, Change::CreateDirectory)
}

/// # 契約
/// - 前: なし
/// - 拒む: セキュリティ属性の指定と `change` の拒むもの
/// - 後: CreateDirectoryA と同じ (名前は UTF-16) @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn create_directory_w(win: &mut Windows, env: &mut Env<'_>, at: At, [name, security]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateDirectoryW";
    // 実機はセキュリティ属性を受け付けて作る (membad プローブの secattr.valid)。属性は無視する。
    let _ = security;
    change(win, env, at, API, name, Chars::Wide, Change::CreateDirectory)
}

/// # 契約
/// - 前: なし
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveDirectory の答え @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn remove_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    change(win, env, at, "RemoveDirectoryA", name, Chars::Ansi, Change::RemoveDirectory)
}

/// # 契約
/// - 前: なし
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveFile の答え @test(sake::folders folders::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn delete_file_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    change(win, env, at, "DeleteFileA", name, Chars::Ansi, Change::RemoveFile)
}

/// 記憶域で開いて、ファイルかディレクトリかを調べる (開いたものはすぐ閉じる)。
///
/// # 契約
/// - 前: なし
/// - 拒む: `read_path` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは FILE_ATTRIBUTE_ARCHIVE で、最後のエラーは変えない。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で INVALID_FILE_ATTRIBUTES。名前の誤りはそのエラーで INVALID_FILE_ATTRIBUTES (日本語版 Windows 実機、guest/sjispath.ja-golden の attr.*) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_file_attributes_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    file_attributes(win, env, at, "GetFileAttributesA", name, Chars::Ansi)
}

/// # 契約
/// - 前: なし
/// - 拒む: `read_path_in` の拒むもの、根そのもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: GetFileAttributesA と同じ (名前は UTF-16) @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_file_attributes_w(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    file_attributes(win, env, at, "GetFileAttributesW", name, Chars::Wide)
}

/// A 版か W 版の GetFileAttributes。
///
/// # 契約
/// - 前: なし
/// - 拒む: `read_path_in` の拒むもの、無い・途中が無い以外の記憶域の失敗なら `End`
/// - 後: 根は隠し・システム・ディレクトリ、ディレクトリは FILE_ATTRIBUTE_DIRECTORY、ファイルは FILE_ATTRIBUTE_ARCHIVE で、最後のエラーは変えない。無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で INVALID_FILE_ATTRIBUTES。名前の誤りはそのエラー @test(the_japanese_host_matches_japanese_windows) @test(sake::widefiles widefiles::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn file_attributes(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, chars: Chars) -> Result<Reply, End> {
    let path = match read_path_in(win, env, at, api, name, chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return win.fail(env, at.thread, error, INVALID_FILE_ATTRIBUTES),
        Named::Raise(reply) => return Ok(reply),
    };
    if path.parts().is_empty() {
        return Ok(Reply::Return(ROOT_ATTRIBUTES));
    }
    match env.host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
        Ok(opened) => {
            env.host.close(opened.file);
            Ok(Reply::Return(FILE_ATTRIBUTE_ARCHIVE))
        }
        Err(StorageError::IsDirectory) => Ok(Reply::Return(FILE_ATTRIBUTE_DIRECTORY)),
        Err(StorageError::NotFound) => win.fail(env, at.thread, WinError::FILE_NOT_FOUND, INVALID_FILE_ATTRIBUTES),
        Err(StorageError::PathNotFound) => win.fail(env, at.thread, WinError::PATH_NOT_FOUND, INVALID_FILE_ATTRIBUTES),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: `full_name` の拒む名前、名前の誤りなら `Unsupported`。NULL の入れ物は書こうとして access violation の答え (membad プローブ)
/// - 後: 入れ物に収まれば完全な名前と終わりの 0 を書き、名前の部分の位置を `file_part` に書いて (区切りで終われば NULL)、名前の長さを返す。収まらなければ何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない (日本語版 Windows 実機、guest/sjispath.ja-golden の full.*) @test(the_japanese_host_matches_japanese_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 書く途中で止まる
fn get_full_path_name_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, size, buffer, file_part]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetFullPathNameA";
    let text = match read_name(win, env, at, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let full = match full_name(&text, win.code_page, &win.current_dir) {
        Ok(full) => full,
        Err(PathError::Guest(_)) => return Err(unsupported(API, "誤りのある名前")),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    let length = u32::try_from(full.bytes.len()).map_err(|_| state("完全な名前の長さ"))?;
    if length >= size {
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    let mut written = full.bytes.clone();
    written.push(0);
    if let Err(reply) = write_guest(win, env, at, buffer, &written)? {
        return Ok(reply);
    }
    if file_part != 0 {
        let part = match full.part {
            Some(offset) => buffer.checked_add(u32::try_from(offset).map_err(|_| state("名前の部分の位置"))?).ok_or_else(|| state("名前の部分の番地"))?,
            None => 0,
        };
        if let Err(reply) = write_guest(win, env, at, file_part, &part.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(length))
}

/// 名前を書く入れ物 (関数ごとに引数の順が違う: GetCurrentDirectoryA は大きさが先、GetWindowsDirectoryA は
/// 入れ物が先。名前のある欄で取り違えを防ぐ)。
struct Out {
    /// 入れ物の番地。
    buffer: u32,
    /// 入れ物の大きさ (バイト)。
    size: u32,
}

/// ディレクトリの名前 `name` を `buffer` (大きさ `size`) へ書く (GetCurrentDirectoryA・GetWindowsDirectoryA)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 入れ物に名前と終わりの 0 が収まれば書いて名前の長さを返す。収まらなければ (大きさ 0 も) 何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない (guest/curdir.golden の get.*、guest/windir.golden)。NULL の入れ物は書こうとして access violation の答え (membad プローブ — 実機は NULL を確かめずに書く) @test(sake::curdir curdir::the_default_host_matches_windows) @test(sake::windir windir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn write_directory(win: &Windows, env: &mut Env<'_>, at: At, Out { buffer, size }: Out, name: &[u8]) -> Result<Reply, End> {
    let length = u32::try_from(name.len()).map_err(|_| state("ディレクトリの名前の長さ"))?;
    if length >= size {
        return Ok(Reply::Return(length.saturating_add(1)));
    }
    let mut written = name.to_vec();
    written.push(0);
    if let Err(reply) = write_guest(win, env, at, buffer, &written)? {
        return Ok(reply);
    }
    Ok(Reply::Return(length))
}

/// 現在のディレクトリの名前を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: `write_directory` と `current_name` の拒むものなら `Unsupported`
/// - 後: `write_directory` で現在のディレクトリの名前を書く @test(sake::curdir curdir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_current_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [size, buffer]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetCurrentDirectoryA";
    let name = current_name(&win.current_dir, win.code_page).map_err(|error| match error {
        PathError::Unsupported(case) => unsupported(API, case),
        PathError::Guest(_) => state("現在のディレクトリの名前の誤り"),
    })?;
    write_directory(win, env, at, Out { buffer, size }, &name)
}

/// Windows のディレクトリの名前を読む。
///
/// # 契約
/// - 前: なし
/// - 拒む: `write_directory` の拒むものなら `Unsupported`
/// - 後: `write_directory` で `C:\\Windows` を書く @test(sake::windir windir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_windows_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [buffer, size]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetWindowsDirectoryA";
    let name = current_name(&HostPath::new(vec![WINDOWS.to_owned()]), win.code_page).map_err(|error| match error {
        PathError::Unsupported(case) => unsupported(API, case),
        PathError::Guest(_) => state("Windows のディレクトリの名前の誤り"),
    })?;
    write_directory(win, env, at, Out { buffer, size }, &name)
}

/// 現在のディレクトリを移る。
///
/// # 契約
/// - 前: なし
/// - 拒む: `read_name` と `resolve` の拒む名前、文字にすると空になる名前、無い・途中が無い・ディレクトリである以外の記憶域の失敗なら `End`
/// - 後: ディレクトリ (根を含む) なら現在のディレクトリをその道筋 (名前の綴りのまま) にして TRUE、最後のエラーは変えない。ファイルなら ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、空の名前は ERROR_INVALID_NAME、使えない文字は ERROR_INVALID_NAME で FALSE (現在のディレクトリは変えない、guest/curdir.golden の set.*・fail.*) @test(sake::curdir curdir::the_default_host_matches_windows)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 最後のエラーを書く途中で止まる
fn set_current_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "SetCurrentDirectoryA";
    if name == 0 {
        // NULL の名前だけは ERROR_INVALID_PARAMETER — ファイルの関数の ERROR_PATH_NOT_FOUND と違う
        // (guest/pathcases.golden の setdir.null)。
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, FALSE);
    }
    let text = match read_name(win, env, at, API, name)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if text.is_empty() {
        return win.fail(env, at.thread, WinError::INVALID_NAME, FALSE);
    }
    let path = match resolve(&text, win.code_page, &win.current_dir) {
        Ok(path) => path,
        Err(PathError::Guest(WinError::PATH_NOT_FOUND)) => return Err(unsupported(API, "文字にすると空になる名前")),
        Err(PathError::Guest(error)) => return win.fail(env, at.thread, error, FALSE),
        Err(PathError::Unsupported(case)) => return Err(unsupported(API, case)),
    };
    if !path.parts().is_empty() {
        match env.host.open(&path, OpenHow { read: true, write: false, create: Create::Never, truncate: false }) {
            Err(StorageError::IsDirectory) => {}
            Ok(opened) => {
                env.host.close(opened.file);
                return win.fail(env, at.thread, WinError::DIRECTORY, FALSE);
            }
            Err(StorageError::NotFound) => return win.fail(env, at.thread, WinError::FILE_NOT_FOUND, FALSE),
            Err(StorageError::PathNotFound) => return win.fail(env, at.thread, WinError::PATH_NOT_FOUND, FALSE),
            Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(End::Host(error)),
        }
    }
    win.current_dir = path;
    Ok(Reply::Return(TRUE))
}
