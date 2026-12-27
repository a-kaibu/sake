//! 開けなかった名前の種類の答え (`refused`) の性質。Windows 実機との照合は guest/attrex.c・guest/widefiles.c の縦断試験。

use sake::win::kernel32::look::Kind;
use crate::look::refused;
use sake::host::StorageError;
use sake::win::error::WinError;

/// 記憶域の全ての失敗のうち、ディレクトリ・無い・途中が無いの三つだけに答え、ファイルとは決して答えない。
#[kani::proof]
#[kani::unwind(1)]
fn refused_opens() {
    let error = match kani::any::<u8>() % 8 {
        0 => StorageError::IsDirectory,
        1 => StorageError::NotFound,
        2 => StorageError::PathNotFound,
        3 => StorageError::AccessDenied,
        4 => StorageError::AlreadyExists,
        5 => StorageError::NotEmpty,
        6 => StorageError::NotDirectory,
        _ => StorageError::Failed,
    };
    let answer = refused(error);
    assert_eq!(answer.is_some(), matches!(error, StorageError::IsDirectory | StorageError::NotFound | StorageError::PathNotFound));
    match answer {
        Some(Ok(kind)) => assert!(kind == Kind::Directory && error == StorageError::IsDirectory),
        Some(Err(missing)) => assert_eq!(missing == WinError::FILE_NOT_FOUND, error == StorageError::NotFound),
        None => {}
    }
}
