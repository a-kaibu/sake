//! MoveFileExA の旗の読み方 (`move_flags`) と、移す・写すときの記憶域の失敗の写し方 (`move_error`・`copy_error`) の、
//! 全ての入力についての性質。名前の読み・開いているファイルとの共有・記憶域の操作と Windows 実機との照合は
//! guest/movecopy.c の縦断試験。

use sake::win::kernel32::relocate::copied;
use crate::relocate::copy_error;
use crate::relocate::guarded;
use crate::relocate::move_error;
use crate::relocate::move_flags;
use sake::svc::attributes::Attributes;
use sake::svc::attributes::Marks;
use sake::host::StorageError;
use sake::win::error::WinError;

/// 1・2・8・0x100 の組だけを受け、REPLACE_EXISTING (1) を含むときだけ置き換える。他の全ての 32 ビットの値は扱わない。
#[kani::proof]
#[kani::unwind(1)]
fn move_flags_replace() {
    let flags: u32 = kani::any();
    let measured = flags & !0x10B == 0;
    match move_flags(flags) {
        Some(replace) => {
            assert!(measured);
            assert_eq!(replace, flags & 1 != 0);
        }
        None => assert!(!measured),
    }
}

/// 任意の記憶域の失敗。
fn any_storage_error() -> StorageError {
    let at: usize = kani::any();
    kani::assume(at < StorageError::ALL.len());
    StorageError::ALL[at]
}

/// 移す: 無い 2、途中が無い 3、在る 183、ディレクトリへ置き換えるか拒まれる 5。他は止める (guest/movecopy.golden)。
#[kani::proof]
#[kani::unwind(1)]
fn move_errors() {
    let error = any_storage_error();
    let expected = match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::ALREADY_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    };
    assert_eq!(move_error(error), expected);
}

/// 写す: 無い 2、途中が無い 3、在る 80、元か先がディレクトリか拒まれる 5。他は止める (guest/movecopy.golden)。
#[kani::proof]
#[kani::unwind(1)]
fn copy_errors() {
    let error = any_storage_error();
    let expected = match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AlreadyExists => Some(WinError::FILE_EXISTS),
        StorageError::IsDirectory | StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotDirectory | StorageError::NotEmpty | StorageError::Failed => None,
    };
    assert_eq!(copy_error(error), expected);
}

/// 写した先の印は元のファイルの印に ARCHIVE と在った先のファイルの印を足したもの。拒む印はファイルの印だけが持つ。
#[kani::proof]
#[kani::unwind(1)]
fn copied_marks() {
    let source_bits: u32 = kani::any();
    let target_bits: u32 = kani::any();
    let bits: u32 = kani::any();
    let source = Attributes::set(source_bits);
    let target = Attributes::set(target_bits);
    let expected = source.archived().joined(target);
    assert_eq!(copied(Some(Marks::File(source)), Some(Marks::File(target))), expected);
    assert_eq!(copied(None, None), Attributes::FRESH_FILE);
    assert_eq!(copied(Some(Marks::Directory(source)), Some(Marks::Directory(target))), Attributes::FRESH_FILE);
    assert_eq!(guarded(Some(Marks::File(target)), bits), target.any(bits));
    assert!(!guarded(Some(Marks::Directory(target)), bits));
    assert!(!guarded(None, bits));
}
