//! 初期化ファイルの関数の引数 (文字列とファイルの名前) の読み方。A 版と W 版で同じ。

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::wide;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::files::inifile::trim;
use sake_winapi::guest::{OrFault, Va};
use sake_winapi::step::Halt;

use super::refused;
use crate::opening::Creating;
use crate::path::{MAX_PATH_CHARS, PathError, decode, resolve, resolve_wide};

/// 引数の名前と既定の値の長さの上限 (これより長い文字列は測っていない)。
const NAME_MOST: usize = 32_767;

/// 区切りの無いファイルの名前を探す Windows のディレクトリ (GetWindowsDirectoryA と同じ記憶域の道筋)。
const WINDOWS_DIR: &str = "Windows";

/// 引数の文字列 (NULL は `None`) を読み、UTF-16 にする。
pub(super) fn read_text(state: &mut dyn Creating, at: Va, chars: Encoding) -> Result<Option<Vec<u16>>, Halt> {
    if at.get() == 0 {
        return Ok(None);
    }
    let unreadable = || refused(Kernel32Case::ProfileArgumentUnreadable);
    let too_long = || refused(Kernel32Case::ProfileArgumentTooLong);
    let limit = NAME_MOST.saturating_add(1);
    match chars {
        Encoding::Ansi => {
            let bytes = state.guest().c_string(at, limit).or_fault()?.map_err(|_| unreadable())?;
            wide(&bytes.ok_or_else(too_long)?, state.code_page()).map(Some).ok_or_else(unreadable)
        }
        Encoding::Wide => state.guest().wide_string(at, limit)?.map(Some).ok_or_else(too_long),
    }
}

/// 節や鍵の名前の引数を読み、前後の空白とタブを除く。
pub(super) fn read_label(state: &mut dyn Creating, at: Va, chars: Encoding) -> Result<Option<Vec<u16>>, Halt> {
    let Some(text) = read_text(state, at, chars)? else { return Ok(None) };
    let label = trim(&text);
    if label.is_empty() {
        return Err(refused(Kernel32Case::ProfileEmptyName));
    }
    Ok(Some(label.to_vec()))
}

/// 問い合わせる節の名前の引数。空の文字列は、どの節の名前でもない (guest/profilew.golden の junk_empty)。
pub(super) fn read_section(state: &mut dyn Creating, at: Va, chars: Encoding) -> Result<Option<Vec<u16>>, Halt> {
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
pub(super) fn file_path(state: &mut dyn Creating, name: Va, chars: Encoding) -> Result<HostPath, Halt> {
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
        Encoding::Ansi => {
            let bytes = state.ansi_path_name(name, limit).or_fault()?.map_err(|_| refused(Kernel32Case::ProfileArgumentUnreadable))?;
            let bytes = bytes.ok_or_else(too_long)?;
            let page = state.name_page();
            let current = base(state, &decode(&bytes, page).map_err(bad)?)?;
            resolve(&bytes, page, &current).map_err(bad)
        }
        Encoding::Wide => {
            let units = state.guest().wide_string(name, limit)?.ok_or_else(too_long)?;
            let current = base(state, &units)?;
            resolve_wide(&sake_text::Wide::new(units), &current).map_err(bad)
        }
    }
}
