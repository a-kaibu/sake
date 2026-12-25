//! OS の失敗を記憶域の失敗へ対応づける。

use std::io;

use sake::host::StorageError;

/// ゲストの結果へ対応づける OS の失敗。`io::ErrorKind` は種類が増えうるので、表に無いものは
/// 全て [`StorageError::Failed`] (実行を止める) にする。
const KNOWN_ERRORS: [(io::ErrorKind, StorageError); 6] = [
    (io::ErrorKind::NotFound, StorageError::NotFound),
    (io::ErrorKind::DirectoryNotEmpty, StorageError::NotEmpty),
    (io::ErrorKind::PermissionDenied, StorageError::AccessDenied),
    (io::ErrorKind::AlreadyExists, StorageError::AlreadyExists),
    (io::ErrorKind::IsADirectory, StorageError::IsDirectory),
    (io::ErrorKind::NotADirectory, StorageError::PathNotFound),
];

/// # 契約
/// - 後: 知っている入出力の失敗の種類なら対応する記憶域の失敗、他は `Failed`
pub(super) fn storage_error(error: &io::Error) -> StorageError {
    let kind = error.kind();
    KNOWN_ERRORS.iter().find(|(known, _)| *known == kind).map_or(StorageError::Failed, |(_, mapped)| *mapped)
}
