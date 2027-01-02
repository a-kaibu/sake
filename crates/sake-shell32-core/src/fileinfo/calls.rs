//! ファイルの種類のアイコンと型の名前 (`SHGetFileInfoA`)。
//!
//! Windows 実機 (guest/shdir.golden、guest/seldir.golden、guest/shinfo.golden) で測った。
//! - SHGFI_ICONLOCATION は、アイコンの在る所 `C:\\Windows\\system32\\imageres.dll` とその番号を SHFILEINFOA に書いて 1、最後のエラーは 0。
//!   ハンドルと属性は 0、種類の名前は空。番号は、名前が在れば何でも -3 (ディレクトリのアイコン)、空の名前は -1033。
//!   SHGFI_SMALLICON と SHGFI_OPENICON と大きさ (cbFileInfo) は答えを変えない。SHGFI_USEFILEATTRIBUTES が無ければ在るディレクトリは
//!   同じ形で番号 -3 (ドライブの根は -1033)、最後のエラーはディレクトリごとのもの ([`standing`])。
//! - SHGFI_DISPLAYNAME と SHGFI_TYPENAME は、ハンドルと属性に 0、問わない方の名前に空を書き、番号は書かない。型と表示する名前の規則は
//!   [`super::names`]。SHGFI_USEFILEATTRIBUTES が無ければ在るものの、在る名前の大文字と小文字で答える。
//! - 何も問わない呼び出し (旗なしか SHGFI_USEFILEATTRIBUTES だけ) は、ハンドル 0 と空の二つの名前を書いて 1、最後のエラーは
//!   ERROR_INVALID_PARAMETER。
//! - SHGFI_USEFILEATTRIBUTES が無く、名前のものが無ければ、SHFILEINFOA に触れずに 0 と、無い所のエラー。
//! - SHGFI_EXETYPE (guest/shexe.golden、規則は [`super::exe`]) は、答えが 0 でなければ hIcon に 0、表示する名前と型の名前に空を書く。
//!   実機はこの三つの欄に呼び出しのたびに違う値を書くので、アプリはそこから何も読めない。

mod existing;
#[cfg(test)]
mod tests;

use sake_save::Save;
use sake_winapi::args::{Ansi, DataLength, FileAttributes, Flags, TextIn};
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::FileInfoAt;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winapi::word::Word;
use sake_winfiles::looking::look;
use sake_winfiles::volume::Kind;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::exe::{Family, MZ, PE, family, of_contents};
use super::request::{DIRECTORY_ICON, EMPTY_ICON, Query, Request, request};
use super::{Filled, Texts};
use crate::cases::Shell32Case;
use crate::folders::Shown;
use crate::shell::{Shell, ensure, guest, refused};
use existing::{Told, texts_of};

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;
/// アイコンの在る所。
const LOCATION: &[u8] = b"C:\\Windows\\system32\\imageres.dll\0";
/// 名前の長さの上限 (MAX_PATH)。
const MAX_PATH: usize = 260;

/// Windows 実機に常にあり、利用者の消せないプログラムのディレクトリ。
const PROGRAM_FILES: &str = "Program Files (x86)";

/// 測った在るディレクトリの、C: の根からの道筋、アイコンの番号、書く最後のエラー。
const STANDING: [(&str, i32, WinError); 6] = [
    ("", EMPTY_ICON, WinError::SUCCESS),
    ("Windows", DIRECTORY_ICON, WinError::SUCCESS),
    ("Windows\\System32", DIRECTORY_ICON, WinError::SUCCESS),
    (PROGRAM_FILES, DIRECTORY_ICON, WinError::NO_TOKEN),
    ("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu", DIRECTORY_ICON, WinError::NO_TOKEN),
    ("Users\\sake\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs", DIRECTORY_ICON, WinError::NO_TOKEN),
];

/// 名前 `name` がアイコンの在る所 (大文字と小文字を区別しない) か。
///
/// # 契約
/// - 後: `C:\\Windows\\system32\\imageres.dll` なら真 @test(only_the_system_library_is_the_location) @test(sake::guests seldir::the_default_host_matches_windows)
#[must_use]
pub fn is_location(name: &[u8]) -> bool {
    LOCATION.strip_suffix(&[0]).is_some_and(|place| place.eq_ignore_ascii_case(name))
}

/// 測った在るディレクトリ `name` の [`STANDING`] の行 (大文字と小文字を区別しない)。測っていない名前は `None`。
fn standing(name: &[u8]) -> Option<(&'static str, i32, WinError)> {
    let rest = name.strip_prefix(b"C:\\")?;
    STANDING.into_iter().find(|(path, _, _)| path.as_bytes().eq_ignore_ascii_case(rest))
}

/// 測っていない使い方。
fn unmeasured() -> Halt {
    refused(Shell32Case::UnmeasuredFileInfo)
}

/// SHFILEINFOA の番地と幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct InfoAt {
    at: Va,
    word: Word,
}

impl InfoAt {
    /// 欄 `writes` を書く。
    fn write(state: &mut dyn Shell, writes: &[(u32, Vec<u8>)]) -> Result<(), Halt> {
        for (at, bytes) in writes {
            refuse_fault(guest(state).write(Va::new(*at), bytes), Shell32Case::UnwritableFileInfo)?;
        }
        Ok(())
    }

    /// 在る所のアイコンの番号 `index` の欄。
    fn located(self, index: i32) -> Vec<(u32, Vec<u8>)> {
        Filled { index, name: LOCATION, kind: &[0] }.writes(self.at.get(), self.word).to_vec()
    }

    /// 名前の欄 `texts`。
    fn named(self, texts: &Texts<'_>) -> Vec<(u32, Vec<u8>)> {
        texts.writes(self.at.get(), self.word)
    }
}

/// 名前の無い `texts` の欄。
const fn blank(attributes: Option<u32>) -> Texts<'static> {
    Texts { display: b"", kind: b"", attributes }
}

/// 答えの決まった呼び出しの一手。
type Turn = Step<ReadWhole, InfoAt>;

/// 無い名前の答え: 何も書かずに FALSE と `error`。
fn missing(state: &mut dyn Shell, error: WinError) -> Turn {
    state.known().lookups.shown(Shown::Icon);
    Step::Done(Answer::fail(error, FALSE))
}

/// 欄を書いた後で TRUE と `error` を答える。フォルダーの組 `shown` を覚えさせる。
fn told(state: &mut dyn Shell, writes: &[(u32, Vec<u8>)], (error, shown): (WinError, Shown)) -> Result<Turn, Halt> {
    state.known().namespace.load();
    state.known().lookups.shown(shown);
    InfoAt::write(state, writes)?;
    Ok(Step::Done(Answer::fail(error, TRUE)))
}

/// 在るディレクトリ `name` (番地 `path`) のアイコンの番号と、書く最後のエラー。無い名前は `None`。[`STANDING`] に無い在る名前と、途中の無い名前は測っていない。
fn standing_icon(state: &mut dyn Shell, path: Va, name: &[u8]) -> Result<Option<(i32, WinError)>, Halt> {
    let found = standing(name);
    if let Some((PROGRAM_FILES, _, _)) = found {
        ensure(state, &[PROGRAM_FILES])?;
    }
    match (look(state.files(), path, Encoding::Ansi)?, found) {
        (Err(WinError::FILE_NOT_FOUND), _) => Ok(None),
        (Ok(_), Some((_, index, error))) => Ok(Some((index, error))),
        (Err(_), _) | (Ok(_), None) => Err(unmeasured()),
    }
}

/// 実行形式の種類 `value` の答え。0 でなければ欄を書く。
fn typed(state: &mut dyn Shell, value: u32, info: InfoAt) -> Result<u32, Halt> {
    if value != 0 {
        InfoAt::write(state, &info.named(&blank(None)))?;
    }
    Ok(value)
}

/// 名前 `name` (番地 `path`) の実行形式の種類。`.bat`・`.cmd`・`.com` は拡張子の答え、他の拡張子は 0 (どちらも最後のエラーは変えない)。
/// `.exe` は無ければ 0 と無い所のエラー、ディレクトリは 0 と ERROR_ACCESS_DENIED、他は全体を読む。
fn exe_type(state: &mut dyn Shell, path: Va, name: &[u8], info: InfoAt) -> Result<Turn, Halt> {
    state.known().namespace.load();
    state.known().lookups.shown(Shown::Icon);
    let value = match family(name) {
        Family::Batch => PE,
        Family::Command => MZ,
        Family::Other => 0,
        Family::Program => {
            let error = match look(state.files(), path, Encoding::Ansi)? {
                Ok(seen) if seen.kind == Kind::File => return Ok(Step::Ask(ReadWhole { path: seen.path, writers: Writers::Allowed }, info)),
                Ok(_) => WinError::ACCESS_DENIED,
                Err(error @ (WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND)) => error,
                Err(_) => return Err(unmeasured()),
            };
            return Ok(Step::Done(Answer::fail(error, 0)));
        }
    };
    Ok(Step::Done(Answer::new(typed(state, value, info)?)))
}

/// `SHGetFileInfoA(名前, 属性, SHFILEINFOA, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 読めないか長すぎる名前、[`request`] の拒む呼び出し、[`STANDING`] に無い在る名前のアイコン、[`texts_of`] の拒む名前、開けない `.exe`、書けない SHFILEINFOA
/// - 後: 欄を書いて TRUE と呼び出しの種類ごとの最後のエラー。無い名前は何も書かずに FALSE と無い所のエラー。実行形式の種類は、空のファイルは 0 と
///   ERROR_FILE_INVALID、共有できなければ 0 と ERROR_SHARING_VIOLATION、他は [`of_contents`] の答え。どれも [`Shown`] のフォルダーの組を覚えさせる @test(the_named_thing_decides_the_answer) @test(a_program_is_read_before_the_answer) @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests shdir::the_default_host_matches_windows) @test(sake::guests seldir::the_default_host_matches_windows) @test(sake::guests shinfo::the_default_host_matches_windows) @test(sake::guests shexe::the_default_host_matches_windows)
pub struct ShGetFileInfoA;

impl Operation for ShGetFileInfoA {
    type Args = (TextIn<Ansi>, FileAttributes, FileInfoAt, DataLength, Flags);
    type State<'a> = &'a mut dyn Shell;
    type Ask = ReadWhole;
    type Next = InfoAt;

    fn start(state: &mut dyn Shell, (path, attributes, info, _size, flags): Self::Args) -> Result<Turn, Halt> {
        let path = path.va();
        let case = Shell32Case::UnreadableFileInfoName;
        let name = refuse_fault(guest(state).c_string(path, MAX_PATH), case)?.ok_or_else(|| refused(case))?;
        let asked = request(Query { attributes: attributes.0, flags: flags.0, empty: name.is_empty() }).ok_or_else(unmeasured)?;
        let info = InfoAt { at: info.at(), word: info.width() };
        match asked {
            Request::Location(index) => {
                let shown = if name.is_empty() { Shown::EmptyName } else { Shown::Icon };
                told(state, &info.located(index), (WinError::SUCCESS, shown))
            }
            Request::Existing => match standing_icon(state, path, &name)? {
                Some((index, error)) => {
                    let shown = if error == WinError::NO_TOKEN { Shown::Localized } else { Shown::Icon };
                    told(state, &info.located(index), (error, shown))
                }
                None => Ok(missing(state, WinError::FILE_NOT_FOUND)),
            },
            Request::Blank => told(state, &info.named(&blank(None)), (WinError::INVALID_PARAMETER, Shown::Icon)),
            Request::NoAttributes => told(state, &info.named(&blank(Some(0))), (WinError::FILE_NOT_FOUND, Shown::Icon)),
            Request::Named(named) => match texts_of(state, named, (path, &name))? {
                Ok(Told { display, kind, attributes }) => told(state, &info.named(&Texts { display: &display, kind: &kind, attributes: Some(attributes) }), (WinError::SUCCESS, Shown::Icon)),
                Err(error) => Ok(missing(state, error)),
            },
            Request::ExeType => exe_type(state, path, &name, info),
        }
    }

    fn resume(state: &mut dyn Shell, info: InfoAt, read: Result<Vec<u8>, Unread>) -> Result<Turn, Halt> {
        let (value, error) = match read {
            Ok(bytes) => of_contents(&bytes),
            Err(Unread::Empty) => (0, WinError::FILE_INVALID),
            Err(Unread::Missing) => (0, WinError::FILE_NOT_FOUND),
            Err(Unread::Shared) => (0, WinError::SHARING_VIOLATION),
            Err(Unread::NoDirectory | Unread::Unopenable | Unread::TooLarge | Unread::NoResources | Unread::Changed) => return Err(unmeasured()),
        };
        Ok(Step::Done(Answer::fail(error, typed(state, value, info)?)))
    }
}
