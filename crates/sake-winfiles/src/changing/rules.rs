//! 名前を変える関数の決まり: 記憶域の失敗の写し、読み取り専用と DACL の拒み方、長すぎる道筋。

use sake_advapi32_core::access::Desired;
use sake_advapi32_core::inherit::{ADD_FILE, ADD_FOLDER, DELETE, DELETE_CHILD, FILES, Node};
use sake_host::{Change, FoldedPath, HostPath, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Grown;
use sake_kernel32_core::files::attributes::{Marks, READONLY};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use crate::files::{Access, Files, Opening, Share};

/// 消すか移すためにファイルを開く、DeleteFile と MoveFile の開き方 (guest/movecopy.golden の共有の行)。
pub const NAME_ONLY: Opening = Opening { access: Access::DELETE, share: Share::ALL, vanishes: false };

/// ディレクトリを作れる道筋の長さの上限 (これ以上は ERROR_FILENAME_EXCED_RANGE、guest/shmkdir.golden)。
const LONGEST: usize = 248;

/// ファイルを開かずに対象を使う操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// ファイルを新しく置く。
    PutFile,
    /// フォルダーを作る。
    MakeFolder,
    /// 消すか移し出す。
    Remove(Node),
    /// 中身を写す。
    Read,
}

/// DACL が `path` に対する操作 `doing` を許すか。ゲストが DACL を置いていない対象は、いつも許す。
///
/// # 契約
/// - 後: ゲストが DACL を置いていない対象はいつも真 @test(nothing_is_refused_without_a_dacl)
#[must_use]
pub fn permits(files: &Files, elevated: bool, path: &FoldedPath, doing: Doing) -> bool {
    let has = |path: &FoldedPath, node: Node, right: u32| !files.governed(path) || files.security(path, node).and_then(|record| record.grants(Desired(right), elevated)) == Some(true);
    let of_parent = |right: u32| path.parent().is_none_or(|parent| has(&parent, Node::Folder, right));
    match doing {
        Doing::PutFile => of_parent(ADD_FILE),
        Doing::MakeFolder => of_parent(ADD_FOLDER),
        Doing::Remove(node) => of_parent(DELETE_CHILD) || has(path, node, DELETE),
        Doing::Read => has(path, Node::File, FILES.read),
    }
}

/// 覚えている印 `marks` の名前を `change` で消すと、読み取り専用で拒まれるか。
///
/// # 契約
/// - 後: ファイルを消すときファイルの印が READONLY を持つか、ディレクトリを消すときディレクトリの印が READONLY を持つか @test(sake::guests fileattr::the_default_host_matches_windows) @kani(read_only_refuses_removal)
#[must_use]
pub const fn read_only(marks: Option<Marks>, change: Change) -> bool {
    match (marks, change) {
        (Some(Marks::File(marks)), Change::RemoveFile) | (Some(Marks::Directory(marks)), Change::RemoveDirectory) => marks.any(READONLY),
        (Some(Marks::File(_) | Marks::Directory(_)) | None, Change::CreateDirectory | Change::CreateTree | Change::RemoveFile | Change::RemoveDirectory) => false,
    }
}

/// 記憶域の変更の失敗を、その変更をする関数の Windows のエラーにする。
///
/// # 契約
/// - 拒む: その変更では起きない失敗と `Failed` は `None` (実行を止める)
/// - 後: CreateDirectoryA は既にあれば ERROR_ALREADY_EXISTS。RemoveDirectoryA は空でなければ ERROR_DIR_NOT_EMPTY、ファイルなら ERROR_DIRECTORY。DeleteFileA はディレクトリなら ERROR_ACCESS_DENIED。どれも、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND、拒まれれば ERROR_ACCESS_DENIED @kani(folders_delete_file_errors) @test(sake::guests folders::the_default_host_matches_windows)
#[must_use]
pub const fn guest_error(change: Change, error: StorageError) -> Option<WinError> {
    match (change, error) {
        (_, StorageError::NotFound) => Some(WinError::FILE_NOT_FOUND),
        (_, StorageError::PathNotFound) => Some(WinError::PATH_NOT_FOUND),
        (_, StorageError::AccessDenied) | (Change::RemoveFile, StorageError::IsDirectory) => Some(WinError::ACCESS_DENIED),
        (Change::CreateDirectory | Change::CreateTree, StorageError::AlreadyExists) => Some(WinError::ALREADY_EXISTS),
        (Change::RemoveDirectory, StorageError::NotEmpty) => Some(WinError::DIR_NOT_EMPTY),
        (Change::RemoveDirectory, StorageError::NotDirectory) => Some(WinError::DIRECTORY),
        (Change::CreateDirectory | Change::CreateTree | Change::RemoveDirectory, StorageError::IsDirectory)
        | (Change::RemoveDirectory | Change::RemoveFile, StorageError::AlreadyExists)
        | (Change::CreateDirectory | Change::CreateTree | Change::RemoveFile, StorageError::NotEmpty | StorageError::NotDirectory)
        | (_, StorageError::Failed) => None,
    }
}

/// SetCurrentDirectoryW が名前の誤り `error` (`resolve_wide` の拒んだもの) で返すエラー。
///
/// # 契約
/// - 後: `resolve_wide` の PATH_NOT_FOUND (空の名前だけ) は ERROR_INVALID_NAME、他はそのまま (guest/curdirw.golden の empty) @kani(folders_wide_errors) @test(sake::guests curdirw::the_default_host_matches_windows)
#[must_use]
pub const fn wide_directory_error(error: WinError) -> WinError {
    if error.number() == WinError::PATH_NOT_FOUND.number() { WinError::INVALID_NAME } else { error }
}

/// 道筋 `path` がディレクトリを作るには長すぎるか (CreateDirectory の類は ERROR_FILENAME_EXCED_RANGE)。ドライブから書いた
/// 単位の数 (`C:` と、部分ごとの区切りと名前) で数える。
#[must_use]
pub fn too_long_to_create(path: &HostPath) -> bool {
    let length = path.parts().iter().fold(2, |length: usize, part| Grown { len: Grown { len: length, more: 1 }.total(), more: part.to_units().len() }.total());
    length >= LONGEST
}

/// 幅 `width` のセキュリティ属性 `security` の記述子の欄 (lpSecurityDescriptor) の番地と長さ。
///
/// # 契約
/// - 拒む: NULL の属性なら `None`
/// - 後: 32 ビットは属性の番地 + 4 の 4 バイト、x64 は + 8 の 8 バイト (番地は 2^32 で回る) @kani(directory_security_fields)
#[must_use]
pub const fn descriptor_field(security: u32, width: Word) -> Option<(u32, usize)> {
    match (security, width) {
        (0, _) => None,
        (given, Word::Narrow) => Some((given.wrapping_add(4), 4)),
        (given, Word::Wide) => Some((given.wrapping_add(8), 8)),
    }
}

/// 記述子の欄のバイト `descriptor` (短い欄の残りは 0) が NULL の記述子か。
///
/// # 契約
/// - 後: 全て 0 のときだけ真 @kani(directory_security_fields)
#[must_use]
pub const fn plain_descriptor(descriptor: [u8; 8]) -> bool {
    u64::from_le_bytes(descriptor) == 0
}

/// ディレクトリを作る関数のセキュリティ属性 `security` を確かめる。記述子の無い属性は長さと継ぐ旗に依らず NULL と同じ
/// (ディレクトリはハンドルを返さないので継ぐ旗は効かない、guest/secdir.golden)。
///
/// # Errors
/// 記述子のある属性 (Windows で測っていない) と、記述子の欄を読めない属性。
pub fn plain_security(mut guest: Guest<'_>, security: SecurityIn) -> Result<(), Halt> {
    let Some((field, len)) = descriptor_field(security.at().get(), security.width()) else { return Ok(()) };
    let refused = |case: Kernel32Case| Halt::Refused(case.into());
    let mut descriptor = [0; 8];
    let read = descriptor.get_mut(..len).ok_or_else(|| refused(Kernel32Case::UnreadableSecurityAttributes))?;
    match guest.read_into(Va::new(field), read) {
        Ok(()) => {}
        Err(Halt::Fault(_)) => return Err(refused(Kernel32Case::UnreadableSecurityAttributes)),
        Err(other @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(other),
    }
    if plain_descriptor(descriptor) { Ok(()) } else { Err(refused(Kernel32Case::SecurityDescriptorGiven)) }
}
