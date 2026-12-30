//! ディレクトリを作る・消す関数とファイルを消す関数 (kernel32 の `CreateDirectoryA`・`RemoveDirectoryA`・
//! `DeleteFileA` と W 版)。
//!
//! 名前は `CreateFileA` と同じく道筋にし ([`crate::path::reading`])、変更は記憶域に任せる。記憶域の失敗を Windows の
//! エラーへ写す表は関数ごとに違う (guest/folders.golden)。

pub mod current;
#[cfg(kani)]
mod proofs;
pub mod rules;
#[cfg(test)]
mod tests;

use sake_advapi32_core::inherit::Node;
use sake_core::end::Broken;
use sake_host::{Change, FoldedPath, HostPath, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::chars::Chars;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use self::rules::{Doing, NAME_ONLY, guest_error, permits, plain_security, read_only, too_long_to_create};
use crate::files::{Files, obstacle_error};
use crate::marking::Marking;
use crate::path::reading::read_path;
use crate::stamps::Entry;
use crate::volume::Kind;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// ディレクトリとファイルを作る・消す関数の触る所。
pub trait Changing: Marking {
    /// 開いているファイルの表。
    fn table(&mut self) -> &mut Files;

    /// 昇格したプロセスか。
    fn elevated(&self) -> bool;

    /// 今のファイルの時刻 (FILETIME)。
    fn clock(&mut self) -> u64;

    /// 記憶域で変える。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn apply(&mut self, path: &HostPath, change: Change) -> Result<(), StorageError>;

    /// 記憶域で開いたファイルの長さ。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn stored_length(&mut self, path: &HostPath) -> Result<u64, StorageError>;

    /// 名前が増えた (`kind` の種類)。
    ///
    /// # Errors
    /// 合図を送れない。
    fn created(&mut self, path: &FoldedPath, kind: Kind) -> Result<(), Halt>;

    /// 名前 (種類 `kind`) が消えた。
    ///
    /// # Errors
    /// 合図を送れない。
    fn gone(&mut self, path: &FoldedPath, kind: Kind) -> Result<(), Halt>;

    /// 消えたファイルかディレクトリを、写像の裏から離す。
    fn unmapped(&mut self, path: &FoldedPath);

    /// 現在のディレクトリを `path` にする。
    fn enter(&mut self, path: HostPath);
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 道筋 `path` のファイルが時刻 `now` に記憶域から消えたことを、時刻・印の表と、変化の通知と、写像へ伝える。
///
/// # Errors
/// 合図を送れない。
pub fn file_removed(state: &mut dyn Changing, path: &FoldedPath, now: u64) -> Result<(), Halt> {
    state.table().removed(path, Entry::File, now);
    state.gone(path, Kind::File)?;
    state.unmapped(path);
    Ok(())
}

/// 根 (名前の無い道筋) を `change` で変える答え。根を作るのは在るディレクトリと同じ ERROR_ALREADY_EXISTS
/// (利用者の実機の管理者の昇格無し。CI の Windows は ERROR_ACCESS_DENIED を返し、環境で分かれるので golden には
/// 載せない、docs/measured/kernel32.md)。根を消すディレクトリは測っていない。
fn root(change: Change) -> Result<Answer, Halt> {
    match change {
        Change::CreateDirectory => Ok(Answer::fail(WinError::ALREADY_EXISTS, FALSE)),
        Change::RemoveFile => Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE)),
        Change::CreateTree | Change::RemoveDirectory => Err(refused(Kernel32Case::PathWithoutName)),
    }
}

/// 開いているハンドルが `change` を拒むなら、その答え。
fn held_open(state: &mut dyn Changing, path: &FoldedPath, change: Change) -> Result<Option<WinError>, Halt> {
    let held = match change {
        Change::RemoveFile => state.table().held_at(path),
        Change::RemoveDirectory => state.table().directory_held(path),
        Change::CreateDirectory | Change::CreateTree => return Ok(None),
    };
    if let Some(obstacle) = state.table().name_obstacle(path, NAME_ONLY) {
        return Ok(Some(obstacle_error(obstacle)));
    }
    if held { Err(refused(Kernel32Case::OpenedWithShareDelete)) } else { Ok(None) }
}

/// 道筋 `path` を `change` で変える。名前と記憶域の失敗は Windows と同じ最後のエラーで FALSE。FILE_SHARE_DELETE の無い
/// ハンドルで開いているファイルを消すなら ERROR_SHARING_VIOLATION、消えるのを待つファイルなら ERROR_ACCESS_DENIED。
/// 他は変えて TRUE (最後のエラーは変えない)。
///
/// # Errors
/// 根のディレクトリと現在のディレクトリを消すこと、FILE_SHARE_DELETE で開いているものを消すこと、DACL が操作を許さない
/// こと、Windows のエラーに写さない記憶域の失敗。
pub fn change_path(state: &mut dyn Changing, path: &HostPath, change: Change) -> Result<Answer, Halt> {
    if path.parts().is_empty() {
        return root(change);
    }
    let folded = path.folded();
    if matches!(change, Change::RemoveDirectory) && folded == state.current_dir().folded() {
        return Err(refused(Kernel32Case::DeleteCurrentDirectory));
    }
    if let Some(error) = held_open(state, &folded, change)? {
        return Ok(Answer::fail(error, FALSE));
    }
    // 248 単位以上の道筋のディレクトリは作らない (guest/treefind.golden の create-long)。
    if matches!(change, Change::CreateDirectory) && too_long_to_create(path) {
        return Ok(Answer::fail(WinError::FILENAME_EXCED_RANGE, FALSE));
    }
    // 読み取り専用のファイルとディレクトリは消さない (guest/fileattr.golden の attr.readonly.delete・rodir.remove)。
    if read_only(state.remembered(&folded), change) {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    let doing = match change {
        Change::CreateDirectory | Change::CreateTree => Doing::MakeFolder,
        Change::RemoveFile => Doing::Remove(Node::File),
        Change::RemoveDirectory => Doing::Remove(Node::Folder),
    };
    let elevated = state.elevated();
    if !permits(state.table(), elevated, &folded, doing) {
        return Err(refused(Kernel32Case::UnmeasuredSecurity));
    }
    if let Err(error) = state.apply(path, change) {
        return match guest_error(change, error) {
            Some(guest) => Ok(Answer::fail(guest, FALSE)),
            None => Err(Halt::Storage(error)),
        };
    }
    let now = state.clock();
    match change {
        Change::CreateDirectory => {
            state.table().born(folded.clone(), Entry::Directory, now);
            state.created(&folded, Kind::Directory)?;
        }
        Change::CreateTree => return Err(Halt::Broken(Broken::State("システムのディレクトリの列を作る変更を API が求めた"))),
        Change::RemoveFile => file_removed(state, &folded, now)?,
        Change::RemoveDirectory => {
            state.table().removed(&folded, Entry::Directory, now);
            state.gone(&folded, Kind::Directory)?;
            state.unmapped(&folded);
        }
    }
    Ok(Answer::new(TRUE))
}

/// 名前 `name` の道筋を `change` で変える。
///
/// # Errors
/// [`read_path`] と [`change_path`] の拒むもの。
pub fn change_name(state: &mut dyn Changing, name: Va, chars: Chars, change: Change) -> Result<Answer, Halt> {
    match read_path(state, name, chars)? {
        Ok((path, _)) => change_path(state, &path, change),
        Err(error) => Ok(Answer::fail(error, FALSE)),
    }
}

fn create(state: &mut dyn Changing, chars: Chars, (name, security): (Va, SecurityIn)) -> Result<Answer, Halt> {
    plain_security(state.guest(), security)?;
    change_name(state, name, chars, Change::CreateDirectory)
}

/// `CreateDirectoryA`。記述子の無い属性は NULL と同じ。
///
/// # Errors
/// [`plain_security`] と [`change_name`] の拒むもの。
pub fn create_directory_a(state: &mut dyn Changing, args: (Va, SecurityIn)) -> Result<Answer, Halt> {
    create(state, Chars::Ansi, args)
}

/// `CreateDirectoryW`: UTF-16 の名前の [`create_directory_a`]。
///
/// # Errors
/// [`create_directory_a`] と同じ。
pub fn create_directory_w(state: &mut dyn Changing, args: (Va, SecurityIn)) -> Result<Answer, Halt> {
    create(state, Chars::Wide, args)
}

/// `RemoveDirectoryA`。
///
/// # Errors
/// [`change_name`] の拒むもの。
pub fn remove_directory_a(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    change_name(state, name, Chars::Ansi, Change::RemoveDirectory)
}

/// `RemoveDirectoryW`。
///
/// # Errors
/// [`change_name`] の拒むもの。
pub fn remove_directory_w(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    change_name(state, name, Chars::Wide, Change::RemoveDirectory)
}

/// `DeleteFileA`。
///
/// # Errors
/// [`change_name`] の拒むもの。
pub fn delete_file_a(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    change_name(state, name, Chars::Ansi, Change::RemoveFile)
}

/// `DeleteFileW`。
///
/// # Errors
/// [`change_name`] の拒むもの。
pub fn delete_file_w(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    change_name(state, name, Chars::Wide, Change::RemoveFile)
}
