//! Windows 実機に常にあるディレクトリを、記憶域に用意する。

use crate::end::End;
use crate::host::{Change, HostPath, StorageError};
use crate::text::Wtf8;
use crate::win::Env;

use super::folders::{SYSTEM, SYSTEM_WOW64, WINDOWS};

/// Windows のディレクトリの下の一時のディレクトリの名前。
const TEMP: &str = "Temp";

/// 起動のときに C: にあるディレクトリ (記憶域の根からの部分。上のディレクトリも一緒に作る): Windows のディレクトリと、その下の一時の
/// ディレクトリとシステムのディレクトリ (Windows 実機には常にある。guest/windir.golden の attr.*)。NScripter は Windows の
/// ディレクトリに "\\temp\\" を足した所に一時のディレクトリを作り、作れるまで待ち続ける。
const SYSTEM_DIRS: [&[&str]; 3] = [&[WINDOWS, TEMP], &[WINDOWS, SYSTEM], &[WINDOWS, SYSTEM_WOW64]];

/// Windows のディレクトリと一時のディレクトリを、無ければ記憶域に作る。
///
/// # 契約
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域に `C:\\Windows` と `C:\\Windows\\Temp` と `C:\\Windows\\system32` と `C:\\Windows\\SysWOW64` がある (同じ名前のファイルがあればそのまま) @test(sake::guests windir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 途中まで作って止まる
pub(in crate::win) fn system_directories(env: &mut Env<'_>) -> Result<(), End> {
    for parts in SYSTEM_DIRS {
        standing_directory(env, parts.iter().map(|part| Wtf8::from(*part)).collect())?;
    }
    Ok(())
}

/// Windows 実機に常にあるディレクトリ (記憶域の根からの部分 `parts`) を、上のディレクトリと一緒に、無ければ記憶域に作る。ゲストには
/// 起動の前からあったものなので、見張る通知には伝えない。
///
/// # 契約
/// - 拒む: 既にある以外の記憶域の失敗なら `End`
/// - 後: 記憶域にそのディレクトリがある (同じ名前のファイルがあればそのまま) @test(sake::guests windir::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 上のディレクトリを作った後で止まる
#[flux_rs::spec(fn(&mut Env, Vec<Wtf8>) -> Result<(), End>)]
pub(in crate::win) fn standing_directory(env: &mut Env<'_>, parts: Vec<Wtf8>) -> Result<(), End> {
    match env.host.change(&HostPath::new(parts), Change::CreateTree) {
        Ok(()) | Err(StorageError::AlreadyExists) => Ok(()),
        Err(error @ (StorageError::NotFound | StorageError::PathNotFound | StorageError::AccessDenied | StorageError::IsDirectory | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(End::Host(error)),
    }
}
