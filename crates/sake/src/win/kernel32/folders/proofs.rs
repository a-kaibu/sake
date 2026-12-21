//! GetSystemDirectoryA などの書く・返す長さの決め方 (`directory_answer`) と GetDriveTypeA の名前の形の分け方
//! (`drive_root`) の全ての入力についての性質。ゲストのメモリの読み書きと Windows 実機との照合は guest/windir.c・
//! guest/trialmisc.c の縦断試験。

use super::{Change, Root, directory_answer, drive_root, drive_strings_answer, guest_error, wide_directory_error};
use crate::host::StorageError;
use crate::svc::attributes::{Attributes, Marks};
use crate::win::error::WinError;

#[kani::proof]
#[kani::unwind(1)]
fn directory_name_answer() {
    let (length, size): (u32, u32) = (kani::any(), kani::any());
    let (writes, returned) = directory_answer(length, size);
    // 終端の 0 まで入るときだけ書き、書いたら名前の長さ、書かなければ要る大きさ (終端込み) を返す。
    assert_eq!(writes, length < size);
    if writes {
        assert_eq!(returned, length);
    } else {
        assert_eq!(returned, length.saturating_add(1));
        assert!(returned >= size || length == u32::MAX);
    }
}

/// GetLogicalDriveStringsA は、並びが収まる大きさなら (終わりの 0 が収まらなくても) 書き、終わりの 0 まで収まるときだけ
/// 並びの長さを返す。任意の長さと大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn drive_strings_answers() {
    let (length, size): (u32, u32) = (kani::any(), kani::any());
    let (writes, returned) = drive_strings_answer(length, size);
    assert_eq!(writes, size >= length);
    if size > length {
        assert_eq!(returned, length);
    } else {
        assert_eq!(returned, length.saturating_add(1));
        assert!(returned > size || length == u32::MAX);
    }
}

fn separator(byte: u8) -> bool {
    byte == b'\\' || byte == b'/'
}

#[kani::proof]
#[kani::unwind(5)]
fn drive_root_forms() {
    let bytes: [u8; 4] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let text = &bytes[..length];
    let lettered = length >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let c_drive = lettered && bytes[0].eq_ignore_ascii_case(&b'C');
    let root_only = lettered && (length == 2 || (length == 3 && separator(bytes[2])));
    match drive_root(text) {
        Root::Empty => assert_eq!(length, 0),
        Root::Fixed => assert!((length == 1 && separator(bytes[0])) || (root_only && c_drive)),
        Root::OtherDrive => assert!(root_only && !c_drive),
        Root::UnderC => assert!(c_drive && length >= 4 && separator(bytes[2])),
        Root::Unmeasured => {
            assert!(length >= 1);
            assert!(!(length == 1 && separator(bytes[0])));
            assert!(!root_only);
            assert!(!(c_drive && separator(bytes[2])));
        }
    }
}

/// CreateDirectoryA・W のセキュリティ属性: NULL は読まず、他は番地 + 4 の記述子の欄を読み、全て 0 のバイトだけを NULL の記述子とする。
#[kani::proof]
#[kani::unwind(1)]
fn directory_security_fields() {
    let security: u32 = kani::any();
    match super::descriptor_field(security) {
        None => assert_eq!(security, 0),
        Some(field) => {
            assert_ne!(security, 0);
            assert_eq!(field, security.wrapping_add(4));
        }
    }
    let bytes: [u8; 4] = kani::any();
    assert_eq!(super::plain_descriptor(bytes), bytes[0] == 0 && bytes[1] == 0 && bytes[2] == 0 && bytes[3] == 0);
}

/// SetCurrentDirectoryW は空の名前 (`resolve_wide` の PATH_NOT_FOUND) だけを ERROR_INVALID_NAME にし、他の名前の誤りは
/// そのまま返す。RemoveDirectoryW は A 版と同じく、無ければ FILE_NOT_FOUND、途中が無ければ PATH_NOT_FOUND、空でなければ
/// DIR_NOT_EMPTY、ファイルなら DIRECTORY、拒まれれば ACCESS_DENIED で、起きない失敗は止める (guest/curdirw.golden)。
#[kani::proof]
#[kani::unwind(1)]
fn folders_wide_errors() {
    let code: u32 = kani::any();
    let mapped = wide_directory_error(WinError(code));
    if code == WinError::PATH_NOT_FOUND.0 {
        assert_eq!(mapped, WinError::INVALID_NAME);
    } else {
        assert_eq!(mapped, WinError(code));
    }
    let error = any_storage_error();
    let expected = match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AccessDenied => Some(WinError::ACCESS_DENIED),
        StorageError::NotEmpty => Some(WinError::DIR_NOT_EMPTY),
        StorageError::NotDirectory => Some(WinError::DIRECTORY),
        StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::Failed => None,
    };
    assert_eq!(guest_error(Change::RemoveDirectory, error), expected);
}

/// 覚えていない名前のファイルは ARCHIVE (0x20)、ディレクトリは DIRECTORY (0x10) だけで、覚えた印はその種類のときだけ答えに出る。
#[kani::proof]
#[kani::unwind(1)]
fn file_attribute_bits_of_files() {
    let bits: u32 = kani::any();
    let marks = Attributes::set(bits);
    assert_eq!(super::file_bits(None), 0x20);
    assert_eq!(super::directory_bits(None), 0x10);
    assert_eq!(super::file_bits(Some(Marks::Directory(marks))), 0x20);
    assert_eq!(super::directory_bits(Some(Marks::File(marks))), 0x10);
    assert_eq!(super::file_bits(Some(Marks::File(marks))), marks.file_bits());
    assert_eq!(super::directory_bits(Some(Marks::Directory(marks))), marks.directory_bits());
    assert_eq!(super::file_bits(Some(Marks::File(Attributes::created(0x100)))), 0x120);
}

/// 読み取り専用で消すのを拒むのは、消す種類と印の種類が合い、READONLY を持つときだけ。作るのは拒まない。
#[kani::proof]
#[kani::unwind(1)]
fn read_only_refuses_removal() {
    let bits: u32 = kani::any();
    let marks = Attributes::set(bits);
    let readonly = bits & 1 != 0;
    assert_eq!(super::read_only(Some(Marks::File(marks)), Change::RemoveFile), readonly);
    assert_eq!(super::read_only(Some(Marks::Directory(marks)), Change::RemoveDirectory), readonly);
    assert!(!super::read_only(Some(Marks::File(marks)), Change::RemoveDirectory));
    assert!(!super::read_only(Some(Marks::Directory(marks)), Change::RemoveFile));
    assert!(!super::read_only(Some(Marks::File(marks)), Change::CreateDirectory));
    assert!(!super::read_only(None, Change::RemoveFile));
    assert!(!super::read_only(None, Change::RemoveDirectory));
}

/// DeleteFileW は A 版と同じ写し: 無ければ FILE_NOT_FOUND、途中が無ければ PATH_NOT_FOUND、拒まれるかディレクトリなら
/// ACCESS_DENIED で、起きない失敗は止める (guest/namecase.golden・guest/folders.golden)。任意の記憶域の失敗。
#[kani::proof]
#[kani::unwind(1)]
fn folders_delete_file_errors() {
    let error = any_storage_error();
    let expected = match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AccessDenied | StorageError::IsDirectory => Some(WinError::ACCESS_DENIED),
        StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => None,
    };
    assert_eq!(guest_error(Change::RemoveFile, error), expected);
}

/// 任意の記憶域の失敗 (どの種類も選びうる)。
///
/// # 契約
/// - 後: StorageError のどれか一つ
fn any_storage_error() -> StorageError {
    let all = [
        StorageError::NotFound,
        StorageError::PathNotFound,
        StorageError::AccessDenied,
        StorageError::IsDirectory,
        StorageError::AlreadyExists,
        StorageError::NotEmpty,
        StorageError::NotDirectory,
        StorageError::Failed,
    ];
    let index: usize = kani::any();
    kani::assume(index < all.len());
    all[index]
}
