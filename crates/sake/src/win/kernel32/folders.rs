//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA`) と、現在のディレクトリ
//! (`GetCurrentDirectoryA`・`SetCurrentDirectoryA`)。
//!
//! 名前は `CreateFileA` と同じく [`crate::win::kernel32::path::resolve`] で記憶域の道筋にし、変更は記憶域
//! ([`crate::host::Storage::change`]) に任せる。記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う
//! (guest/folders.golden)。


use crate::win::Env;
use crate::end::End;
use crate::host::{Change, HostPath, StorageError};
use crate::text::Wtf8;

/// Windows のディレクトリの名前 (`C:\\Windows`、CI の Windows 実機と同じ、guest/windir.golden)。
pub const WINDOWS: &str = "Windows";
/// [`SYSTEM`] の、記憶域に置かれた綴り (guest/searchpath.golden の long [c:\windows\SYSTEM32])。
const SYSTEM_STORED: &str = "System32";
/// Windows のディレクトリの下の 32 ビットのシステムのディレクトリの名前 (guest/wow64dir.golden)。
pub const SYSTEM_WOW64: &str = "SysWOW64";

/// Windows のディレクトリの下の一時のディレクトリの名前。
pub const TEMP: &str = "Temp";

/// 起動のときに C: にあるディレクトリ (記憶域の根からの部分。上のディレクトリも一緒に作る): Windows のディレクトリと、その下の一時の
/// ディレクトリとシステムのディレクトリ (Windows 実機には常にある。guest/windir.golden の attr.*)。NScripter は Windows の
/// ディレクトリに "\\temp\\" を足した所に一時のディレクトリを作り、作れるまで待ち続ける。
const SYSTEM_DIRS: [&[&str]; 3] = [&[WINDOWS, TEMP], &[WINDOWS, SYSTEM_STORED], &[WINDOWS, SYSTEM_WOW64]];

/// Windows のディレクトリと一時のディレクトリを、無ければ記憶域に作る。
///
/// # 契約
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域に `C:\\Windows` と `C:\\Windows\\Temp` と `C:\\Windows\\System32` と `C:\\Windows\\SysWOW64` がある (同じ名前のファイルがあればそのまま) @test(sake::guests windir::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 途中まで作って止まる
pub(in crate::win) fn system_directories(env: &mut Env<'_>) -> Result<(), End> {
    for parts in SYSTEM_DIRS {
        present(env, parts)?;
    }
    Ok(())
}

/// C: の `parts` のディレクトリを、上のディレクトリも一緒に、無ければ記憶域に作る。
///
/// # 契約
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域にその名前のものがある (同じ名前のファイルがあればそのまま) @test(sake::guests windir::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 上のディレクトリだけを作って止まる
#[flux_rs::spec(fn(&mut Env, &[&str]) -> Result<(), End>)]
pub fn present(env: &mut Env<'_>, parts: &[&str]) -> Result<(), End> {
    let path = HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect());
    match env.host.change(&path, Change::CreateTree) {
        Ok(()) | Err(StorageError::AlreadyExists) => Ok(()),
        Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}

