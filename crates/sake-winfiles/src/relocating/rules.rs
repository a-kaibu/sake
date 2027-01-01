//! 移す・写す関数の決まり: MoveFileEx の旗、記憶域の失敗の写し、写し先を拒む印と、写した先の印。

use sake_host::{FoldedPath, StorageError};
use sake_kernel32_core::files::attributes::{Attributes, Marks};
use sake_winapi::error::WinError;

use crate::files::{Access, Obstacle, Opening, Share};

/// MOVEFILE_REPLACE_EXISTING。
const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;

/// MOVEFILE_COPY_ALLOWED (同じボリュームの中では効かない)。
const MOVEFILE_COPY_ALLOWED: u32 = 0x2;

/// MOVEFILE_WRITE_THROUGH (sake の記憶域は書いた時点で記憶域にある)。
const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

/// MOVEFILE_CREATE_HARDLINK の上の、意味の無いビット (guest/movecopy.golden の ex.unknown_flag は無視して移す)。
const UNKNOWN_FLAG: u32 = 0x100;

/// MoveFileExA の旗が、先に在るファイルを置き換えるか。
///
/// # 契約
/// - 拒む: REPLACE_EXISTING・COPY_ALLOWED・WRITE_THROUGH・0x100 の外のビットを含めば `None`
/// - 後: REPLACE_EXISTING を含めば真 @kani(move_flags_replace) @test(sake::guests moveprogress::the_default_host_matches_windows)
#[must_use]
pub const fn move_flags(flags: u32) -> Option<bool> {
    if flags & !(MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED | MOVEFILE_WRITE_THROUGH | UNKNOWN_FLAG) != 0 {
        return None;
    }
    Some(flags & MOVEFILE_REPLACE_EXISTING != 0)
}

/// `to` が `from` の下 (`from` 自身を含めない) か。ディレクトリを自分の下へ移すのは ERROR_INVALID_PARAMETER (move.dir_into_itself)。
///
/// # 契約
/// - 後: `to` が `from` より長く `from` で始まるか @test(sake::guests movecopy::the_default_host_matches_windows)
#[must_use]
pub(super) fn into_itself(from: &FoldedPath, to: &FoldedPath) -> bool {
    to.parts().len() > from.parts().len() && to.parts().starts_with(from.parts())
}

/// 移すときの記憶域の失敗の Windows のエラー。
///
/// # 契約
/// - 拒む: 移すときに起きない失敗 (`NotEmpty`・`NotDirectory`) と `Failed` は `None`
/// - 後: 無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、先が在れば ERROR_ALREADY_EXISTS、置き換える先がディレクトリか拒まれれば ERROR_ACCESS_DENIED @kani(move_errors)
#[must_use]
pub const fn move_error(error: StorageError) -> Option<WinError> {
    match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::ALREADY_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    }
}

/// 写すときの記憶域の失敗の Windows のエラー。
///
/// # 契約
/// - 拒む: 写すときに起きない失敗 (`NotEmpty`・`NotDirectory`) と `Failed` は `None`
/// - 後: 無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、先が在れば ERROR_FILE_EXISTS、元か先がディレクトリか拒まれれば ERROR_ACCESS_DENIED @kani(copy_errors)
#[must_use]
pub const fn copy_error(error: StorageError) -> Option<WinError> {
    match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::FILE_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    }
}

/// 覚えている印 `marks` がファイルの印で、立つ所 `bits` のどれかを持つか (置き換えと写しを拒む印)。
///
/// # 契約
/// - 後: ファイルの印が `bits` のどれかを持つなら真、ディレクトリの印と覚えていない名前は偽 @test(sake::guests fileattr::the_default_host_matches_windows) @kani(copied_marks)
#[must_use]
pub const fn guarded(marks: Option<Marks>, bits: u32) -> bool {
    match marks {
        Some(Marks::File(marks)) => marks.any(bits),
        Some(Marks::Directory(_)) | None => false,
    }
}

/// 写した先の印。
///
/// 元の印 `source` (覚えていなければ作った直後の印) に ARCHIVE と在った先のファイルの印 `target` を足す
/// (attr.readonly.copy.to・target.copy_hidden_source.to・combo.copy_hidden_onto_marked.to・guest/movecopy.golden の copy.onto_temporary)。
///
/// # 契約
/// - 後: 元のファイルの印の `archived` と、在った先のファイルの印の和 @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests movecopy::the_default_host_matches_windows) @kani(copied_marks)
#[must_use]
pub const fn copied(source: Option<Marks>, target: Option<Marks>) -> Attributes {
    Marks::file_or(source, Attributes::FRESH_FILE).archived().joined(Marks::file_or(target, Attributes::FRESH_DIRECTORY))
}

/// ERROR_USER_MAPPED_FILE。
pub const USER_MAPPED_FILE: WinError = WinError::code::<1224>();

/// CopyFileA が元を開くときに許す共有 (書いている他のハンドルがあっても読む、guest/movecopy.golden の copy.open_source_read_share)。
pub const SOURCE: Opening = Opening { access: Access::READ, share: Share { read: true, write: true, delete: false }, vanishes: false };

/// CopyFileA が先を開くときに許す共有 (読んでいる他のハンドルがあっても書く、copy.open_target_shared)。
pub const TARGET: Opening = Opening { access: Access::WRITE, share: Share { read: true, write: true, delete: false }, vanishes: false };

/// 写しが開いたハンドルと衝突するのが、元でなく先だけか。
///
/// # 契約
/// - 後: 元に衝突が無く先に有れば真 @test(prop_only_the_target_is_blamed_when_the_source_is_free)
#[must_use]
pub const fn only_target_blocked(source: Option<Obstacle>, target: Option<Obstacle>) -> bool {
    source.is_none() && target.is_some()
}
