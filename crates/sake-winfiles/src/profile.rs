//! 初期化ファイル (.ini) の関数: GetPrivateProfileStringA・GetPrivateProfileIntA・WritePrivateProfileStringA。
//!
//! 中身の読み方と書き方は [`sake_kernel32_core::files::inifile`]。ファイルの名前に区切り (`\`・`/`) もドライブも無ければ
//! Windows のディレクトリから探す。`.\名前` や完全な名前は CreateFileA と同じく読む (Windows 実機 guest/profile.golden)。
//! 書く関数の答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る (消すだけでも空のファイルができる)。名前と値が
//! 三つとも NULL (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す (Windows 実機 guest/profwrite.golden)。

#[cfg(test)]
mod tests;

use sake_host::{Create, HostPath, OpenHow};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::wide;
use sake_kernel32_core::files::inifile::answer::{Ask, Edit, answer, edited};
use sake_kernel32_core::files::inifile::trim;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{Capacity, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{OrFault, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::files::{Access, Opening, Share};
use crate::opening::Creating;
use crate::path::{MAX_PATH_CHARS, PathError, decode, resolve};
use crate::relocating::length_before;
use crate::stamps::{Entry, Pinned};
use crate::volume::Kind;
use crate::watches::emptied;
use crate::whole::{ReadWhole, Store, Transfer, Unread, Writers};

/// 引数の名前と既定の値の長さの上限 (これより長い文字列は測っていない)。
const NAME_MOST: usize = 32_767;

/// 区切りの無いファイルの名前を探す Windows のディレクトリ (GetWindowsDirectoryA と同じ記憶域の道筋)。
const WINDOWS_DIR: &str = "Windows";

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 読み終えたら問い合わせに答えて、入れ物 `out` へ書く (GetPrivateProfileIntA は NULL)。
    Answering {
        /// 問い合わせ。
        ask: Ask,
        /// 答えを書く入れ物。
        out: Va,
    },
    /// 読み終えたら変えた中身を書く。
    Editing {
        /// 変更。
        edit: Edit,
        /// 書くファイル。
        path: HostPath,
    },
    /// 書き終えたら 1 を返す。
    Stored,
}

type Moved = Result<Step<Transfer, Next>, Halt>;

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 引数の文字列 (NULL は `None`) を読み、UTF-16 にする。
fn read_text(state: &mut dyn Creating, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let unreadable = || refused(Kernel32Case::ProfileArgumentUnreadable);
    let bytes = state.guest().c_string(at, NAME_MOST.saturating_add(1)).or_fault()?.map_err(|_| unreadable())?;
    let bytes = bytes.ok_or_else(|| refused(Kernel32Case::ProfileArgumentTooLong))?;
    wide(&bytes, state.code_page()).map(Some).ok_or_else(unreadable)
}

/// 節や鍵の名前の引数を読み、前後の空白とタブを除く。
fn read_label(state: &mut dyn Creating, at: Va) -> Result<Option<Vec<u16>>, Halt> {
    let Some(text) = read_text(state, at)? else { return Ok(None) };
    let label = trim(&text);
    if label.is_empty() {
        return Err(refused(Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(label.to_vec()))
}

/// 初期化ファイルの名前を記憶域の道筋にする。区切りもドライブも無い名前は Windows のディレクトリの中、他は現在の
/// ディレクトリから解釈する。
fn file_path(state: &mut dyn Creating, name: Va) -> Result<HostPath, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let bytes = state.ansi_path_name(name, MAX_PATH_CHARS.saturating_add(1)).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileArgumentUnreadable))?;
    let bytes = bytes.ok_or_else(|| refused(Kernel32Case::NameOverMaxPath))?;
    let page = state.name_page();
    let bad = |error: PathError| match error {
        PathError::Guest(_) => refused(Kernel32Case::ProfileInvalidFileName),
        PathError::Unsupported(case) => refused(case),
    };
    let units = decode(&bytes, page).map_err(bad)?;
    let separated = units.iter().any(|unit| matches!(*unit, 0x5C | 0x2F));
    let drive = units.contains(&0x3A);
    let current = match (separated, drive) {
        (false, false) => HostPath::new(vec![sake_text::Wtf8::from(WINDOWS_DIR)]),
        (true, _) => state.current_dir().clone(),
        (false, true) => return Err(refused(Kernel32Case::ProfileDriveRelativeName)),
    };
    resolve(&bytes, page, &current).map_err(bad)
}

const fn reading(path: HostPath, next: Next) -> Step<Transfer, Next> {
    Step::Ask(Transfer::Read(ReadWhole { path, writers: Writers::Allowed }), next)
}

/// 読めない訳の、扱わない場合。無いファイルと空のファイルは呼ぶ側が先に分ける。
const fn unread_case(unread: Unread) -> Kernel32Case {
    match unread {
        Unread::Missing | Unread::Empty | Unread::NoDirectory | Unread::Unopenable => Kernel32Case::ProfileFileUnopenable,
        Unread::Shared => Kernel32Case::ProfileFileShared,
        Unread::TooLarge => Kernel32Case::ProfileFileTooLarge,
        Unread::NoResources => Kernel32Case::ProfileNoSystemResources,
        Unread::Changed => Kernel32Case::ProfileFileChanged,
    }
}

/// ファイルの中身 `data` (無ければ `None`) で問い合わせに答え、入れ物へ書く。
fn answered(state: &mut dyn Creating, ask: &Ask, out: Va, data: Option<&[u8]>) -> Moved {
    let reply = answer(data, ask, state.code_page()).map_err(refused)?;
    if !reply.bytes.is_empty() {
        state.guest().write(out, &reply.bytes).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileBufferUnwritable))?;
    }
    Ok(Step::Done(Answer::fail(reply.error, reply.value)))
}

/// ファイル `path` の中身を `data` に置き換える。開き、変化を知らせて表に登録してから、書くのを頼む。
fn replace(state: &mut dyn Creating, path: &HostPath, data: Vec<u8>) -> Moved {
    let folded = path.folded();
    let opening = Opening { access: Access::WRITE, share: Share { read: true, write: false, delete: false }, vanishes: false };
    if state.obstacle(&folded, opening).is_some() || state.mapped(&folded).is_some() {
        return Err(refused(Kernel32Case::ProfileFileShared));
    }
    let length = length_before(state, path)?;
    let how = OpenHow { read: false, write: true, create: Create::IfMissing, truncate: true };
    let opened = state.open_stored(path, how).map_err(|_| refused(Kernel32Case::ProfileFileUnopenable))?;
    let now = state.clock();
    if !opened.existed {
        state.created(&folded, Kind::File)?;
        state.table().born(folded.clone(), Entry::File, now);
    } else if let Some(length) = length {
        state.changed(&folded, emptied(length))?;
        state.table().wrote(&folded, now, Pinned::default());
    }
    let file = state.table().insert(opened.file, folded, opening, opened.len);
    Ok(Step::Ask(Transfer::Store(Store { file, data }), Next::Stored))
}

/// 読み終えた (か読めなかった) 後。
fn resumed(state: &mut dyn Creating, next: Next, read: Result<Vec<u8>, Unread>) -> Moved {
    match next {
        Next::Answering { ask, out } => match read {
            Ok(data) => answered(state, &ask, out, Some(&data)),
            Err(Unread::Missing) => answered(state, &ask, out, None),
            Err(Unread::Empty) => answered(state, &ask, out, Some(&[])),
            Err(unread) => Err(refused(unread_case(unread))),
        },
        Next::Editing { edit, path } => {
            let data = match read {
                Ok(data) => data,
                Err(Unread::Missing | Unread::Empty) => Vec::new(),
                Err(unread) => return Err(refused(unread_case(unread))),
            };
            let data = edited(&data, &edit, state.code_page()).map_err(refused)?;
            replace(state, &path, data)
        }
        Next::Stored => match read {
            Ok(_) => Ok(Step::Done(Answer::new(1))),
            Err(_) => Err(refused(Kernel32Case::ProfileWriteFailed)),
        },
    }
}

/// `GetPrivateProfileStringA`: 節 `section` の鍵 `key` の値を入れ物 `out` (大きさ `size`) へ書く。
///
/// # Errors
/// NULL か書けない入れ物と大きさ 0、読めないか長すぎる引数、空の名前、前後の空白が測られていない既定の値、扱わない
/// 名前とファイル。
pub fn get_string(state: &mut dyn Creating, (section, key, default, out, size, file): (Va, Va, Va, Va, Capacity, Va)) -> Moved {
    if out.get() == 0 {
        return Err(refused(Kernel32Case::ProfileNullBuffer));
    }
    if size.0 == 0 {
        return Err(refused(Kernel32Case::ProfileZeroSize));
    }
    state.guest().writable(out, sake_num::host_len(size.0)).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileBufferUnwritable))?;
    let section = read_label(state, section)?;
    let key = read_label(state, key)?;
    let mut default = read_text(state, default)?.absent_default(Absent::Omitted);
    // 既定の値は後ろの空白だけを除く (guest/profile.golden の missing_trail)。前の空白と後ろのタブは測っていない。
    while default.last() == Some(&0x20) {
        default.pop();
    }
    if matches!(default.first(), Some(0x20 | 0x09)) || matches!(default.last(), Some(0x09)) {
        return Err(refused(Kernel32Case::ProfileDefaultBlankUnmeasured));
    }
    let path = file_path(state, file)?;
    Ok(reading(path, Next::Answering { ask: Ask::Text { section, key, default, size: size.0 }, out }))
}

/// `GetPrivateProfileIntA`: 節 `section` の鍵 `key` の数を返す。
///
/// # Errors
/// NULL の節か鍵 (測っていない)、読めないか長すぎる引数、空の名前、扱わない名前とファイル。
pub fn get_int(state: &mut dyn Creating, (section, key, default, file): (Va, Va, Number, Va)) -> Moved {
    let section = read_label(state, section)?.ok_or_else(|| refused(Kernel32Case::ProfileNullName))?;
    let key = read_label(state, key)?.ok_or_else(|| refused(Kernel32Case::ProfileNullName))?;
    let path = file_path(state, file)?;
    Ok(reading(path, Next::Answering { ask: Ask::Number { section, key, default: default.0 }, out: Va::new(0) }))
}

/// `WritePrivateProfileStringA`: 節 `section` の鍵 `key` を値 `value` にする。
///
/// # Errors
/// 節が NULL で鍵か値がある呼び出し、書けば読み直せなくなる名前や値、扱わない名前とファイル。
pub fn write_string(state: &mut dyn Creating, (section, key, value, file): (Va, Va, Va, Va)) -> Moved {
    if section.get() == 0 && key.get() == 0 && value.get() == 0 {
        return Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
    }
    let section = read_label(state, section)?.ok_or_else(|| refused(Kernel32Case::ProfileNullSection))?;
    let key = read_label(state, key)?;
    let value = read_text(state, value)?;
    let unreadable_back = section.contains(&0x5D)
        || key.as_ref().is_some_and(|key| key.contains(&0x3D) || matches!(key.first(), Some(0x3B | 0x5B)))
        || [Some(&section), key.as_ref(), value.as_ref()].into_iter().flatten().any(|text| text.iter().any(|unit| matches!(*unit, 0x0A | 0x0D)));
    if unreadable_back {
        return Err(refused(Kernel32Case::ProfileUnwritableText));
    }
    let path = file_path(state, file)?;
    Ok(reading(path.clone(), Next::Editing { edit: Edit { section, key, value }, path }))
}

/// `GetPrivateProfileStringA` の処理。
#[derive(Clone, Copy, Debug)]
pub struct GetString;

/// `GetPrivateProfileIntA` の処理。
#[derive(Clone, Copy, Debug)]
pub struct GetInt;

/// `WritePrivateProfileStringA` の処理。
#[derive(Clone, Copy, Debug)]
pub struct WriteString;

macro_rules! operation {
    ($name:ident, $start:path, $args:ty) => {
        impl Operation for $name {
            type State<'a> = &'a mut dyn Creating;
            type Args = $args;
            type Ask = Transfer;
            type Next = Next;

            fn start(state: &mut dyn Creating, args: $args) -> Moved {
                $start(state, args)
            }

            fn resume(state: &mut dyn Creating, next: Next, read: Result<Vec<u8>, Unread>) -> Moved {
                resumed(state, next, read)
            }
        }
    };
}

operation!(GetString, get_string, (Va, Va, Va, Va, Capacity, Va));
operation!(GetInt, get_int, (Va, Va, Number, Va));
operation!(WriteString, write_string, (Va, Va, Va, Va));
