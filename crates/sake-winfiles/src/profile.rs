//! 初期化ファイル (.ini) の関数: GetPrivateProfileString・GetPrivateProfileInt・WritePrivateProfileString の A 版と W 版。
//!
//! 中身の読み方と書き方は [`sake_kernel32_core::files::inifile`]。ファイルの名前に区切り (`\`・`/`) もドライブも無ければ
//! Windows のディレクトリから探す。`.\名前` や完全な名前は CreateFileA と同じく読む (Windows 実機 guest/profile.golden)。
//! 書く関数の答えは 1 で、最後のエラーは変えない。ファイルが無ければ作る (消すだけでも空のファイルができる)。名前と値が
//! 三つとも NULL (書き出しの求め) はファイルに触れず、0 と ERROR_FILE_NOT_FOUND を返す (Windows 実機 guest/profwrite.golden)。
//! W 版の引数は UTF-16 のまま運び、ファイルの文字の形に合わせるのは中身を読んだ後 (Windows 実機 guest/profilew.golden)。

#[cfg(test)]
mod tests;

use sake_host::{Create, HostPath, OpenHow};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::wide;
use sake_kernel32_core::files::chars::Chars;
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
use crate::path::{MAX_PATH_CHARS, PathError, decode, resolve, resolve_wide};
use crate::relocating::length_before;
use crate::stamps::{Entry, Pinned};
use crate::volume::Kind;
use crate::watches::emptied;
use crate::whole::{Transfer, Unread, reading, storing};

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
fn read_text(state: &mut dyn Creating, at: Va, chars: Chars) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let unreadable = || refused(Kernel32Case::ProfileArgumentUnreadable);
    let too_long = || refused(Kernel32Case::ProfileArgumentTooLong);
    let limit = NAME_MOST.saturating_add(1);
    match chars {
        Chars::Ansi => {
            let bytes = state.guest().c_string(at, limit).or_fault()?.map_err(|_| unreadable())?;
            wide(&bytes.ok_or_else(too_long)?, state.code_page()).map(Some).ok_or_else(unreadable)
        }
        Chars::Wide => state.guest().wide_string(at, limit)?.map(Some).ok_or_else(too_long),
    }
}

/// 節や鍵の名前の引数を読み、前後の空白とタブを除く。
fn read_label(state: &mut dyn Creating, at: Va, chars: Chars) -> Result<Option<Vec<u16>>, Halt> {
    let Some(text) = read_text(state, at, chars)? else { return Ok(None) };
    let label = trim(&text);
    if label.is_empty() {
        return Err(refused(Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(label.to_vec()))
}

/// 問い合わせる節の名前の引数。空の文字列は、どの節の名前でもない (guest/profilew.golden の junk_empty)。
fn read_section(state: &mut dyn Creating, at: Va, chars: Chars) -> Result<Option<Vec<u16>>, Halt> {
    let Some(text) = read_text(state, at, chars)? else { return Ok(None) };
    if !text.is_empty() && trim(&text).is_empty() {
        return Err(refused(Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(trim(&text).to_vec()))
}

/// 区切りの無い名前はどこから、区切りのある名前はどこから解釈するか。
fn base(state: &dyn Creating, units: &[u16]) -> Result<HostPath, Halt> {
    let separated = units.iter().any(|unit| matches!(*unit, 0x5C | 0x2F));
    let drive = units.contains(&0x3A);
    match (separated, drive) {
        (false, false) => Ok(HostPath::new(vec![sake_text::Wtf8::from(WINDOWS_DIR)])),
        (true, _) => Ok(state.current_dir().clone()),
        (false, true) => Err(refused(Kernel32Case::ProfileDriveRelativeName)),
    }
}

/// 初期化ファイルの名前を記憶域の道筋にする。区切りもドライブも無い名前は Windows のディレクトリの中、他は現在の
/// ディレクトリから解釈する。
fn file_path(state: &mut dyn Creating, name: Va, chars: Chars) -> Result<HostPath, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let bad = |error: PathError| match error {
        PathError::Guest(_) => refused(Kernel32Case::ProfileInvalidFileName),
        PathError::Unsupported(case) => refused(case),
    };
    let limit = MAX_PATH_CHARS.saturating_add(1);
    let too_long = || refused(Kernel32Case::NameOverMaxPath);
    match chars {
        Chars::Ansi => {
            let bytes = state.ansi_path_name(name, limit).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileArgumentUnreadable))?;
            let bytes = bytes.ok_or_else(too_long)?;
            let page = state.name_page();
            let current = base(state, &decode(&bytes, page).map_err(bad)?)?;
            resolve(&bytes, page, &current).map_err(bad)
        }
        Chars::Wide => {
            let units = state.guest().wide_string(name, limit)?.ok_or_else(too_long)?;
            let current = base(state, &units)?;
            resolve_wide(&sake_text::Wide::new(units), &current).map_err(bad)
        }
    }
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
    Ok(storing(state, (opened, folded, opening), data, Next::Stored))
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

/// GetPrivateProfileString の引数: 節、鍵、既定の値、入れ物、入れ物の大きさ、ファイル。
type StringArgs = (Va, Va, Va, Va, Capacity, Va);
/// GetPrivateProfileInt の引数: 節、鍵、既定の値、ファイル。
type IntArgs = (Va, Va, Number, Va);
/// WritePrivateProfileString の引数: 節、鍵、値、ファイル。
type WriteArgs = (Va, Va, Va, Va);

/// 節 `section` の鍵 `key` の値を入れ物 `out` (大きさ `size` 文字) へ書く。
fn get_string(state: &mut dyn Creating, chars: Chars, (section, key, default, out, size, file): StringArgs) -> Moved {
    if out.get() == 0 {
        return Err(refused(Kernel32Case::ProfileNullBuffer));
    }
    if size.0 == 0 {
        return Err(refused(Kernel32Case::ProfileZeroSize));
    }
    let width = match chars {
        Chars::Ansi => 1,
        Chars::Wide => 2,
    };
    let room = sake_num::host_len(size.0).saturating_mul(width);
    state.guest().writable(out, room).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileBufferUnwritable))?;
    let section = read_section(state, section, chars)?;
    let key = read_label(state, key, chars)?;
    let mut default = read_text(state, default, chars)?.absent_default(Absent::Omitted);
    // 既定の値は後ろの空白だけを除く (guest/profile.golden の missing_trail)。前の空白と後ろのタブは測っていない。
    while default.last() == Some(&0x20) {
        default.pop();
    }
    if matches!(default.first(), Some(0x20 | 0x09)) || matches!(default.last(), Some(0x09)) {
        return Err(refused(Kernel32Case::ProfileDefaultBlankUnmeasured));
    }
    let path = file_path(state, file, chars)?;
    Ok(reading(path, Next::Answering { ask: Ask::Text { section, key, default, size: size.0, chars }, out }))
}

/// 節 `section` の鍵 `key` の数を返す。
fn get_int(state: &mut dyn Creating, chars: Chars, (section, key, default, file): IntArgs) -> Moved {
    let section = read_section(state, section, chars)?.ok_or_else(|| refused(Kernel32Case::ProfileNullName))?;
    let key = read_label(state, key, chars)?.ok_or_else(|| refused(Kernel32Case::ProfileNullName))?;
    let path = file_path(state, file, chars)?;
    Ok(reading(path, Next::Answering { ask: Ask::Number { section, key, default: default.0 }, out: Va::new(0) }))
}

/// 節 `section` の鍵 `key` を値 `value` にする。
fn write_string(state: &mut dyn Creating, chars: Chars, (section, key, value, file): WriteArgs) -> Moved {
    if section.get() == 0 && key.get() == 0 && value.get() == 0 {
        return Ok(Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
    }
    let section = read_label(state, section, chars)?.ok_or_else(|| refused(Kernel32Case::ProfileNullSection))?;
    let key = read_label(state, key, chars)?;
    let value = read_text(state, value, chars)?;
    let path = file_path(state, file, chars)?;
    Ok(reading(path.clone(), Next::Editing { edit: Edit { section, key, value }, path }))
}

macro_rules! operation {
    ($(#[$doc:meta])* $name:ident, $start:ident, $chars:ident, $args:ty) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug)]
        pub struct $name;

        impl Operation for $name {
            type State<'a> = &'a mut dyn Creating;
            type Args = $args;
            type Ask = Transfer;
            type Next = Next;

            fn start(state: &mut dyn Creating, args: $args) -> Moved {
                $start(state, Chars::$chars, args)
            }

            fn resume(state: &mut dyn Creating, next: Next, read: Result<Vec<u8>, Unread>) -> Moved {
                resumed(state, next, read)
            }
        }
    };
}

operation!(
    /// `GetPrivateProfileStringA` の処理。
    GetStringA, get_string, Ansi, StringArgs
);
operation!(
    /// `GetPrivateProfileStringW` の処理。
    GetStringW, get_string, Wide, StringArgs
);
operation!(
    /// `GetPrivateProfileIntA` の処理。
    GetIntA, get_int, Ansi, IntArgs
);
operation!(
    /// `GetPrivateProfileIntW` の処理。
    GetIntW, get_int, Wide, IntArgs
);
operation!(
    /// `WritePrivateProfileStringA` の処理。
    WriteStringA, write_string, Ansi, WriteArgs
);
operation!(
    /// `WritePrivateProfileStringW` の処理。
    WriteStringW, write_string, Wide, WriteArgs
);
