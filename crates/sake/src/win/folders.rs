//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA`)。
//!
//! 名前は `CreateFileA` と同じく [`super::path::resolve`] で記憶域の道筋にし、変更は記憶域
//! ([`crate::host::Storage::change`]) に任せる。記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う
//! (guest/folders.golden)。

use super::api::{Api, At, FALSE, TRUE, api, unsupported};
use super::error::WinError;
use super::path::{MAX_PATH_CHARS, PathError, resolve};
use super::{Env, Reply, Windows, access_violation};
use crate::end::End;
use crate::guest::Va;
use crate::host::{Change, HostPath, StorageError};

/// ディレクトリとファイルを作る・消す関数。
pub static APIS: [Api; 3] = [
    api!("kernel32", "CreateDirectoryA", create_directory_a, 2),
    api!("kernel32", "RemoveDirectoryA", remove_directory_a, 1),
    api!("kernel32", "DeleteFileA", delete_file_a, 1),
];

/// 記憶域の変更の失敗を、その変更をする関数の Windows のエラーにする。
///
/// # 契約
/// - 前: なし
/// - 拒む: その変更では起きない失敗と `Failed` は `None` (実行を止める)
/// - 後: CreateDirectoryA は既にあれば ERROR_ALREADY_EXISTS。RemoveDirectoryA は空でなければ ERROR_DIR_NOT_EMPTY、ファイルなら ERROR_DIRECTORY。DeleteFileA はディレクトリなら ERROR_ACCESS_DENIED。どれも、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、拒まれれば ERROR_ACCESS_DENIED @test(the_default_host_matches_windows)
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

/// ANSI 版のファイルの関数 `api` の名前の引数 `name` を読み、記憶域の道筋にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL の名前、MAX_PATH を超える名前、`resolve` の扱わない道筋なら `api` の `Unsupported`。kome の失敗は `End`
/// - 後: 道筋。`resolve` の拒む名前はそのエラーの `Fail`、読めなければ呼び出し元のスレッドの access violation の `Raise` @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読む途中で止まる
pub(crate) fn read_path(win: &Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32) -> Result<Named, End> {
    if name == 0 {
        return Err(unsupported(api, "NULL の名前"));
    }
    let limit = MAX_PATH_CHARS.saturating_add(1);
    let text = match env.mem(win.process, |mem| mem.read_c_string(Va::new(name), limit))? {
        Ok(Some(text)) => text,
        Ok(None) => return Err(unsupported(api, "MAX_PATH を超える名前")),
        // 名前の変換は呼び出し元のスレッドの中で行うので、読めなければ例外になる。
        Err(fault) => return Ok(Named::Raise(Reply::Raise(access_violation(at.eip, fault)))),
    };
    match resolve(&text) {
        Ok(path) => Ok(Named::Path(path)),
        Err(PathError::Guest(error)) => Ok(Named::Fail(error)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
    }
}

/// 名前 `name` の道筋を `change` で変える。
///
/// # 契約
/// - 前: なし
/// - 拒む: `read_path` の拒むもの、名前の無い道筋 (根や `.`)、FILE_SHARE_DELETE で開いているファイルを消すこと、`guest_error` の写さない記憶域の失敗なら `End`
/// - 後: 名前と記憶域の失敗は Windows と同じ最後のエラーで FALSE。FILE_SHARE_DELETE の無いハンドルで開いているファイルを消すなら ERROR_SHARING_VIOLATION で FALSE。他は変えて TRUE (最後のエラーは変えない) @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
/// - 順序: 名前を読み、開いているファイルを確かめてから記憶域で変える
fn change(win: &mut Windows, env: &mut Env<'_>, at: At, api: &'static str, name: u32, change: Change) -> Result<Reply, End> {
    let path = match read_path(win, env, at, api, name)? {
        Named::Path(path) => path,
        Named::Fail(error) => return win.fail(env, at.thread, error, FALSE),
        Named::Raise(reply) => return Ok(reply),
    };
    if path.parts().is_empty() {
        return Err(unsupported(api, "名前の無い道筋 (根か現在のディレクトリ)"));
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
/// - 後: `change` の CreateDirectory の答え @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn create_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name, security]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "CreateDirectoryA";
    if security != 0 {
        return Err(unsupported(API, "セキュリティ属性の指定"));
    }
    change(win, env, at, API, name, Change::CreateDirectory)
}

/// # 契約
/// - 前: なし
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveDirectory の答え @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn remove_directory_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    change(win, env, at, "RemoveDirectoryA", name, Change::RemoveDirectory)
}

/// # 契約
/// - 前: なし
/// - 拒む: `change` の拒むもの
/// - 後: `change` の RemoveFile の答え @test(the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — `change` の失敗
fn delete_file_a(win: &mut Windows, env: &mut Env<'_>, at: At, [name]: [u32; 1]) -> Result<Reply, End> {
    change(win, env, at, "DeleteFileA", name, Change::RemoveFile)
}
