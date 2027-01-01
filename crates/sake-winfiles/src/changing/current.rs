//! 現在のディレクトリを移る (kernel32 の `SetCurrentDirectoryA`・`SetCurrentDirectoryW`)。

use sake_host::{HostPath, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::chars::Chars;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Changing;
use super::rules::wide_directory_error;
use crate::path::reading::read_path;
use crate::path::{MAX_PATH_CHARS, PathError, resolve};

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 現在のディレクトリを `path` へ移る。ディレクトリ (根を含む) なら現在のディレクトリをその道筋 (名前の綴りのまま) にして
/// TRUE、最後のエラーは変えない。ファイルなら ERROR_DIRECTORY、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ
/// ERROR_PATH_NOT_FOUND で FALSE (現在のディレクトリは変えない)。
///
/// # Errors
/// 無い・途中が無い・ディレクトリである以外の記憶域の失敗。
pub fn move_to(state: &mut dyn Changing, path: HostPath) -> Result<Answer, Halt> {
    if !path.parts().is_empty() {
        match state.stored_length(&path).map(drop) {
            Err(StorageError::IsDirectory) => {}
            Ok(()) => return Ok(Answer::fail(WinError::DIRECTORY, FALSE)),
            Err(StorageError::NotFound) => return Ok(Answer::fail(WinError::FILE_NOT_FOUND, FALSE)),
            Err(StorageError::PathNotFound) => return Ok(Answer::fail(WinError::PATH_NOT_FOUND, FALSE)),
            Err(error @ (StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed)) => return Err(Halt::Storage(error)),
        }
    }
    state.enter(path);
    Ok(Answer::new(TRUE))
}

/// `SetCurrentDirectoryA`。空の名前と使えない文字は ERROR_INVALID_NAME で FALSE、他は [`move_to`]
/// (guest/curdir.golden の set.*・fail.*)。
///
/// # Errors
/// NULL の名前、MAX_PATH を超える名前、文字にすると空になる名前と、[`move_to`] の拒むもの。
pub fn set_current_directory_a(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    let refused = |case: Kernel32Case| Halt::Refused(case.into());
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let text = state.guest().c_string(name, MAX_PATH_CHARS.saturating_add(1))?.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
    if text.is_empty() {
        return Ok(Answer::fail(WinError::INVALID_NAME, FALSE));
    }
    match resolve(&text, state.name_page(), state.current_dir()) {
        Ok(path) => move_to(state, path),
        Err(PathError::Guest(WinError::PATH_NOT_FOUND)) => Err(refused(Kernel32Case::NameEmptyAsText)),
        Err(PathError::Guest(error)) => Ok(Answer::fail(error, FALSE)),
        Err(PathError::Unsupported(case)) => Err(refused(case)),
    }
}

/// `SetCurrentDirectoryW`。空の名前は ERROR_INVALID_NAME、他は [`move_to`] (guest/curdirw.golden)。
///
/// # Errors
/// [`read_path`] と [`move_to`] の拒むもの。
pub fn set_current_directory_w(state: &mut dyn Changing, (name,): (Va,)) -> Result<Answer, Halt> {
    match read_path(state, name, Chars::Wide)? {
        Ok((path, _)) => move_to(state, path),
        Err(error) => Ok(Answer::fail(wide_directory_error(error), FALSE)),
    }
}
