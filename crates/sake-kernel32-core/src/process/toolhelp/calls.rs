//! プロセスとモジュールの一覧の写しを読む処理 (kernel32 の `Process32First`・`Process32Next`・`Module32First`・
//! `Module32Next` と W 版)。
//!
//! 規則は Windows 実機で測った (guest/toolhelp.golden・guest/toolmod.golden)。
//! - 項目の dwSize が項目より小さければ、ANSI の Module32 は ERROR_INVALID_PARAMETER、他は ERROR_BAD_LENGTH。写しで
//!   ないハンドルは ERROR_INVALID_HANDLE、終わりは ERROR_NO_MORE_FILES。どれも FALSE で項目に触れない。小さい dwSize と
//!   写しでないハンドルが重なる組は扱わない。
//! - ANSI は終わりの 0 までの名前とパスを書き、W は欄の全てを書く。ANSI の `Module32Next` は th32ProcessID を書かない。
//! - 成功は最後のエラーを変えない。

use crate::process::toolhelp::Closed;
use crate::process::toolhelp::Walk;
use sake_winapi::encoding::Encoding;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_core::end::Broken;

use super::{Snapshots, SnapshotKey, entry_bytes, file_name, filled_units, numbers, terminated, wide_entry_bytes};
use crate::cases::Kernel32Case;
use crate::codepage::{CodePage, wide};
use crate::handles::Object;
use crate::word::{FALSE, TRUE};

#[cfg(test)]
pub(super) mod tests;

/// PROCESSENTRY32 の大きさ (dwSize を含む)。
const PROCESS_LEN: u32 = 296;
/// PROCESSENTRY32W の大きさ。
const WIDE_PROCESS_LEN: u32 = 556;
/// MODULEENTRY32 の大きさ。
const MODULE_LEN: u32 = 548;
/// MODULEENTRY32W の大きさ。
const WIDE_MODULE_LEN: u32 = 1064;
/// szModule の長さ (終わりの 0 を含む)。
const NAME_LEN: usize = 256;
/// szExePath の長さ (終わりの 0 を含む)。
const PATH_LEN: usize = 260;
/// ANSI の項目の szExePath の位置。
const PATH_AT: u32 = 288;
/// ANSI の項目の szModule の位置。
const NAME_AT: u32 = 32;
/// th32ProcessID の位置 (dwSize の後から数える)。
const PROCESS_AT: usize = 4;

/// 写しを読む関数の触る所。
pub trait Walking {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// ハンドルの指すもの。
    fn held(&self, handle: Handle) -> Option<Object>;

    /// 開いている写し。
    fn snapshots(&mut self) -> &mut Snapshots;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// このプロセスの番号。
    fn pid(&self) -> u32;
}

/// 関数の引数 (写しのハンドル、項目の番地)。
pub type Args = (Handle, Va);

/// 起こらないはずの状態。
pub(super) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 項目の dwSize と写しの確かめの結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Checked {
    /// 写しを読む。
    Read(SnapshotKey),
    /// このエラーで FALSE。
    Fail(WinError),
    /// 測っていない組 (扱わない)。
    Unmeasured,
}

/// 項目の dwSize `size` (項目は `least` バイト、小さければ `short`) と、ハンドルの指す写し `key` の確かめ。
pub(super) const fn checked(size: u32, least: u32, short: WinError, key: Option<SnapshotKey>) -> Checked {
    match (size < least, key) {
        (true, Some(_)) => Checked::Fail(short),
        (true, None) => Checked::Unmeasured,
        (false, None) => Checked::Fail(WinError::INVALID_HANDLE),
        (false, Some(key)) => Checked::Read(key),
    }
}

/// 項目とハンドルを確かめる。読む写しか、FALSE の答え。
fn opened(state: &mut dyn Walking, (handle, entry): Args, least: u32, short: WinError) -> Result<Result<SnapshotKey, Answer>, Halt> {
    let [size] = state.guest().words::<1>(entry)?;
    let key = match state.held(handle) {
        Some(Object::Snapshot(key)) => Some(key),
        Some(
            Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Event(_) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Change(_) | Object::Port(_) | Object::Socket(_) | Object::Section(..) | Object::Directory(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Shared(_),
        )
        | None => None,
    };
    match checked(size, least, short, key) {
        Checked::Read(key) => Ok(Ok(key)),
        Checked::Fail(error) => Ok(Err(Answer::fail(error, FALSE))),
        Checked::Unmeasured => Err(Halt::Refused(Kernel32Case::SnapshotSizeAndHandle.into())),
    }
}

/// 項目の番地 `entry` から `offset` の位置へ `bytes` を書く。
fn put(state: &mut dyn Walking, entry: Va, offset: u32, bytes: &[u8]) -> Result<(), Halt> {
    state.guest().write(entry.wrapping_add(offset), bytes)
}

/// 次のプロセスの項目を書く。
fn process(state: &mut dyn Walking, args: Args, walk: Walk, width: Encoding) -> Result<Answer, Halt> {
    let least = match width {
        Encoding::Ansi => PROCESS_LEN,
        Encoding::Wide => WIDE_PROCESS_LEN,
    };
    let key = match opened(state, args, least, WinError::BAD_LENGTH)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let Some(process) = state.snapshots().process(key, walk).map_err(|Closed| broken("ハンドルの写しが無い"))? else {
        return Ok(Answer::fail(WinError::NO_MORE_FILES, FALSE));
    };
    let bytes = match width {
        Encoding::Ansi => entry_bytes(&process),
        Encoding::Wide => wide_entry_bytes(&process, &wide(&process.name, state.code_page()).ok_or(broken("ANSI の名前を UTF-16 にできない"))?),
    };
    put(state, args.1, 4, &bytes)?;
    Ok(Answer::new(TRUE))
}

/// 次のモジュールの項目を書く。
fn module(state: &mut dyn Walking, args: Args, walk: Walk, width: Encoding) -> Result<Answer, Halt> {
    let (least, short) = match width {
        Encoding::Ansi => (MODULE_LEN, WinError::INVALID_PARAMETER),
        Encoding::Wide => (WIDE_MODULE_LEN, WinError::BAD_LENGTH),
    };
    let key = match opened(state, args, least, short)? {
        Ok(key) => key,
        Err(answer) => return Ok(answer),
    };
    let Some(module) = state.snapshots().module(key, walk).map_err(|Closed| broken("ハンドルの写しが無い"))? else {
        return Ok(Answer::fail(WinError::NO_MORE_FILES, FALSE));
    };
    let entry = args.1;
    let mut bytes = numbers(&module, state.pid());
    match width {
        Encoding::Wide => {
            let code_page = state.code_page();
            let path = wide(&module.path, code_page).ok_or(broken("ANSI のパスを UTF-16 にできない"))?;
            let name = wide(file_name(&module.path), code_page).ok_or(broken("ANSI の名前を UTF-16 にできない"))?;
            bytes.extend(filled_units(&name, NAME_LEN));
            bytes.extend(filled_units(&path, PATH_LEN));
            put(state, entry, 4, &bytes)?;
        }
        Encoding::Ansi => {
            if walk == Walk::First {
                put(state, entry, 4, &bytes)?;
            } else {
                // Next は th32ProcessID を飛ばして、その前と後を書く。
                let after = bytes.split_off(PROCESS_AT.saturating_add(4));
                bytes.truncate(PROCESS_AT);
                put(state, entry, 4, &bytes)?;
                put(state, entry, 12, &after)?;
            }
            put(state, entry, NAME_AT, &terminated(file_name(&module.path), NAME_LEN))?;
            put(state, entry, PATH_AT, &terminated(&module.path, PATH_LEN))?;
        }
    }
    Ok(Answer::new(TRUE))
}

/// `Process32First(写し, 項目)`。
///
/// # Errors
/// 項目を読み書きできなければアクセス違反。小さい dwSize と写しでないハンドルの組は扱わない使い方。
pub fn process32_first(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    process(state, args, Walk::First, Encoding::Ansi)
}

/// `Process32Next(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn process32_next(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    process(state, args, Walk::Next, Encoding::Ansi)
}

/// `Process32FirstW(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn process32_first_wide(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    process(state, args, Walk::First, Encoding::Wide)
}

/// `Process32NextW(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn process32_next_wide(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    process(state, args, Walk::Next, Encoding::Wide)
}

/// `Module32First(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn module32_first(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    module(state, args, Walk::First, Encoding::Ansi)
}

/// `Module32Next(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn module32_next(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    module(state, args, Walk::Next, Encoding::Ansi)
}

/// `Module32FirstW(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn module32_first_wide(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    module(state, args, Walk::First, Encoding::Wide)
}

/// `Module32NextW(写し, 項目)`。
///
/// # Errors
/// [`process32_first`] と同じ。
pub fn module32_next_wide(state: &mut dyn Walking, args: Args) -> Result<Answer, Halt> {
    module(state, args, Walk::Next, Encoding::Wide)
}
