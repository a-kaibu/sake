//! ファイルを移す・写す関数 (kernel32 の `MoveFileA`・`MoveFileExA`・`CopyFileA` と W 版)。
//!
//! 名前は `CreateFileA` と同じく道筋にし ([`crate::path::reading`])、移す・写すは記憶域に任せる。開いているファイルとの
//! 共有の判定と、記憶域の失敗を Windows のエラーへ写す表は関数ごとに違う。規則は全て Windows 実機で測った
//! (guest/movecopy.golden)。W 版は名前を UTF-16 で読む他は A 版と同じ (guest/movecopyw.golden)。

pub mod copy;
pub mod linking;
pub mod moving;
#[cfg(kani)]
mod proofs;
pub mod rules;
#[cfg(test)]
mod tests;

use sake_host::{FileIdentity, FoldedPath, HostPath, Relocation, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::changing::Changing;
use crate::files::{Obstacle, Opening};
use crate::path::reading::read_path;
use crate::volume::Kind;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 名前を移したときに、先で起きたこと。
#[derive(Clone, Copy, Debug)]
pub struct Move {
    /// 置き換えたファイルがあったか。
    pub replaced: bool,
    /// ARCHIVE が新しく付いたか。
    pub archived: bool,
}

/// 移す・写す関数の触る所。
pub trait Relocating: Changing {
    /// 記憶域で移すか写す。写したファイルの長さを返す。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn shift(&mut self, from: &HostPath, to: &HostPath, how: Relocation) -> Result<u64, StorageError>;

    /// 記憶域で `existing` の中身を指す名前 `name` を足す。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn link(&mut self, existing: &HostPath, name: &HostPath) -> Result<(), StorageError>;

    /// 中身の識別。無いものは `None`。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn identity(&mut self, path: &HostPath) -> Result<Option<FileIdentity>, StorageError>;

    /// `opening` で開けない訳。
    fn obstacle(&mut self, path: &FoldedPath, opening: Opening) -> Option<Obstacle>;

    /// ディレクトリ `path` の下のファイルを裏にする写像があるか。
    fn mapped_below(&self, path: &FoldedPath) -> bool;

    /// `path` のファイルを裏にする最も大きい写像の大きさ。
    fn mapped(&self, path: &FoldedPath) -> Option<u32>;

    /// ディレクトリの変化を待つ者がいるか。
    fn watching(&self) -> bool;

    /// 名前を移したことを写像の裏の道筋へ伝える。
    fn moved_mapping(&mut self, from: &FoldedPath, to: &FoldedPath);

    /// 名前を移した変化を知らせる。
    ///
    /// # Errors
    /// 合図を送れない。
    fn told_move(&mut self, names: (&FoldedPath, &FoldedPath), kind: Kind, seen: Move) -> Result<(), Halt>;

    /// ファイルへ `len` バイトを写した変化を知らせる。`before` は在った先の長さ。
    ///
    /// # Errors
    /// 合図を送れない。
    fn told_copy(&mut self, to: &FoldedPath, before: Option<u64>, len: u64) -> Result<(), Halt>;
}

/// 読んだ二つの名前の道筋。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 元の道筋。
    pub from: HostPath,
    /// 先の道筋。
    pub to: HostPath,
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 道筋 `path` のファイルの今の長さ (開いていれば、その長さ)。
///
/// # Errors
/// 開いていないファイルを記憶域で開けなければ、その失敗。
pub fn length_of(state: &mut dyn Relocating, path: &HostPath) -> Result<u64, StorageError> {
    match state.table().known_length(&path.folded()) {
        Some(len) => Ok(len),
        None => state.stored_length(path),
    }
}

/// 変化を伝えるために、変える前の `path` のファイルの長さを調べる (通知が一つも無ければ調べない)。
///
/// # Errors
/// 無い・途中が無い・ディレクトリ以外の記憶域の失敗。
pub fn length_before(state: &mut dyn Relocating, path: &HostPath) -> Result<Option<u64>, Halt> {
    if !state.watching() {
        return Ok(None);
    }
    match state.stored_length(path) {
        Ok(len) => Ok(Some(len)),
        Err(StorageError::NotFound | StorageError::PathNotFound | StorageError::IsDirectory) => Ok(None),
        Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => Err(Halt::Storage(error)),
    }
}

/// `left` と `right` が同じファイルを指すか (大文字と小文字を除いて同じ道筋か、ハードリンクの二つの名前)。
///
/// # Errors
/// 無い・途中が無い以外の記憶域の失敗。
pub fn same_file(state: &mut dyn Relocating, left: &HostPath, right: &HostPath) -> Result<bool, Halt> {
    if left.folded() == right.folded() {
        return Ok(true);
    }
    let node = |state: &mut dyn Relocating, path: &HostPath| match state.identity(path) {
        Ok(found) => Ok(found.map(|identity| identity.node)),
        Err(StorageError::NotFound | StorageError::PathNotFound) => Ok(None),
        Err(error) => Err(Halt::Storage(error)),
    };
    let Some(left) = node(state, left)? else { return Ok(false) };
    Ok(node(state, right)? == Some(left))
}

/// 文字の形 `chars` のゲストの名前 `from` と `to` を順に道筋にする。名前を読めないか拒むなら、そのエラー。
///
/// # Errors
/// [`read_path`] の拒むものと、名前の無い道筋 (根)。
pub fn read_pair(state: &mut dyn Relocating, chars: Encoding, from: Va, to: Va) -> Result<Result<Pair, WinError>, Halt> {
    let mut read = |name: Va| -> Result<Result<HostPath, WinError>, Halt> {
        match read_path(state, name, chars)? {
            Ok((path, _)) if path.parts().is_empty() => Err(refused(Kernel32Case::PathWithoutName)),
            Ok((path, _)) => Ok(Ok(path)),
            Err(error) => Ok(Err(error)),
        }
    };
    let from = match read(from)? {
        Ok(path) => path,
        Err(error) => return Ok(Err(error)),
    };
    Ok(read(to)?.map(|to| Pair { from, to }))
}

const fn answer(error: WinError) -> Answer {
    Answer::fail(error, FALSE)
}
