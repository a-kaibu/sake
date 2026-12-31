//! UTF-16 の単位で組み立てた名前で、ものを調べ、ディレクトリを一つ作り、中身を並べる。ゲストの引数でなく、処理の途中で作った名前を
//! 渡す関数 (imagehlp の道筋を扱う関数、shell32 の途中ごと作る関数) が使う。

use sake_host::{Change, HostPath, Listed, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_text::Wide;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::changing::{Changing, change_path};
use crate::directories::Directories;
use crate::looking::look_at;
use crate::marking::Marking;
use crate::path::{BACKSLASH, DOT, Ending, PathError, QUESTION, STAR, decode, ending_of, ntfs_order, resolve_wide, search_units};
use crate::searching::Searching;

#[cfg(test)]
mod tests;

/// [`read_long`] が読む名前の長さの上限 (UNICODE_STRING の文字の数)。
const LONGEST_NAME: usize = 32767;

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// A 版の関数の、MAX_PATH より長くてもよい名前 `name` を読んで単位にする。
///
/// # Errors
/// 32767 バイトを超える名前と、読めない文字は止まる。読めなければ [`Halt::Fault`]。
pub fn read_long(state: &mut (impl Directories + ?Sized), name: Va) -> Result<Vec<u16>, Halt> {
    let bytes = state.ansi_path_name(name, LONGEST_NAME.saturating_add(1))?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
    match decode(&bytes, state.name_page()) {
        Ok(units) => Ok(units),
        Err(PathError::Unsupported(case)) => Err(refused(case)),
        Err(PathError::Guest(_)) => Err(refused(Kernel32Case::PathWithoutName)),
    }
}

/// 正規化を省かせる `\\?\` で始まる名前か (MAX_PATH の決まりが掛からない)。
fn verbatim(units: &[u16]) -> bool {
    units.starts_with(&[BACKSLASH, BACKSLASH, QUESTION, BACKSLASH])
}

/// 名前 `units` の道筋。C: 以外のドライブと MAX_PATH を超える名前は ERROR_PATH_NOT_FOUND。
fn resolved(state: &(impl Directories + ?Sized), units: &[u16]) -> Result<Result<HostPath, WinError>, Halt> {
    match resolve_wide(&Wide::new(units.to_vec()), state.current_dir()) {
        Ok(path) => Ok(Ok(path)),
        Err(PathError::Guest(error)) => Ok(Err(error)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(PathError::Unsupported(Kernel32Case::NameOverMaxPath)) if !verbatim(units) => Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(PathError::Unsupported(case)) => Err(refused(case)),
    }
}

/// 名前 `units` のものの属性 (GetFileAttributes と同じ見方)。無いか名前の誤りはそのエラー。
///
/// # Errors
/// 扱わない形の名前と、無い・途中が無い以外の記憶域の失敗。
pub fn attributes(state: &mut (impl Marking + ?Sized), units: &[u16]) -> Result<Result<u32, WinError>, Halt> {
    let path = match resolved(state, units)? {
        Ok(path) => path,
        Err(error) => return Ok(Err(error)),
    };
    let ending = if path.parts().is_empty() { Ending::Name } else { ending_of(units) };
    Ok(look_at(state, path, ending)?.map(|seen| seen.attributes))
}

/// 名前 `units` のディレクトリを一つ作る。作れなければそのエラー (在れば ERROR_ALREADY_EXISTS)。
///
/// # Errors
/// 扱わない形の名前と根、[`change_path`] の拒むもの。
pub fn create(state: &mut dyn Changing, units: &[u16]) -> Result<Result<(), WinError>, Halt> {
    let path = match resolved(state, units)? {
        Ok(path) => path,
        Err(error) => return Ok(Err(error)),
    };
    if path.parts().is_empty() {
        return Err(refused(Kernel32Case::PathWithoutName));
    }
    let made = change_path(state, &path, Change::CreateDirectory)?;
    Ok(match made.error {
        Some(error) => Err(error),
        None => Ok(()),
    })
}

/// ディレクトリ `dir` (空か区切りで終わる単位) の中身を、FindFirstFile(`dir` + `*.*`) と同じ見方で名前の順に並べる
/// (`.` と `..` は無い)。無いディレクトリと、つないだ道筋が MAX_PATH を超えるものは ERROR_PATH_NOT_FOUND、ファイルなら ERROR_DIRECTORY。
///
/// # Errors
/// 扱わない形の名前と、記憶域の他の失敗。
pub fn list(state: &mut dyn Searching, dir: &[u16]) -> Result<Result<Vec<Listed>, WinError>, Halt> {
    let mut pattern = dir.to_vec();
    pattern.extend_from_slice(&[STAR, DOT, STAR]);
    let search = match search_units(&pattern, state.current_dir()) {
        Ok(search) => search,
        Err(PathError::Guest(error)) => return Ok(Err(error)),
        Err(PathError::Unsupported(Kernel32Case::DriveOtherThanC)) => return Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(PathError::Unsupported(case)) => return Err(refused(case)),
    };
    match state.list(&search.dir) {
        Ok(mut listed) => {
            listed.sort_by_cached_key(|entry| ntfs_order(&entry.name));
            Ok(Ok(listed))
        }
        Err(StorageError::NotFound | StorageError::PathNotFound) => Ok(Err(WinError::PATH_NOT_FOUND)),
        Err(StorageError::NotDirectory) => Ok(Err(WinError::DIRECTORY)),
        Err(error @ (StorageError::AccessDenied | StorageError::IsDirectory | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::Failed)) => Err(Halt::Storage(error)),
    }
}
