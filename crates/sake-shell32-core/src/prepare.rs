//! 書く前の道筋の用意 (`SHPathPrepareForWriteA`)。
//!
//! Windows 実機 (guest/pathwrite.golden、guest/shprepare.golden、固定のドライブの道筋) で測った規則:
//! - 旗の IGNOREFILENAME (4) は最後の `\` の後ろを除いた道筋を、空になれば空を扱う。NOWRITECHECK (8) は答えを変えない。
//!   持ち主は答えを変えない (失敗の最後のエラーは実行ごとに違う)。
//! - 空の道筋は S_OK と ERROR_PATH_NOT_FOUND。在るフォルダー (根も、終わりの `\` のあるものも) は S_OK と ERROR_INVALID_PARAMETER、
//!   ファイルは 0x8007010b と ERROR_DIRECTORY、使えない名前は 0x8007007b と ERROR_INVALID_NAME。
//! - 無い道筋は、DIRCREATE (1) なら途中も作って在るフォルダーの答え。作れないか作る旗が無ければ 0x80070003 と
//!   ERROR_PATH_NOT_FOUND で、プロセスで最初のその失敗だけは最後のエラーが 0。ドライブから始まらない道筋は作らない。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_kernel32_core::files::chars::Chars;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{Ansi, Flags, Hwnd, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winfiles::spelled;
use sake_winfiles::volume::{Kind, read_text};

use crate::cases::Shell32Case;
use crate::folders::Shown;
use crate::mkdir::calls::{make_all, settled};
use crate::shell::{Shell, refused};

/// S_OK。
const S_OK: u32 = 0;
/// HRESULT_FROM_WIN32 (ERROR_PATH_NOT_FOUND)。
const PATH_NOT_FOUND: u32 = 0x8007_0003;
/// HRESULT_FROM_WIN32 (ERROR_DIRECTORY)。
const NOT_DIRECTORY: u32 = 0x8007_010B;
/// HRESULT_FROM_WIN32 (ERROR_INVALID_NAME)。
const INVALID_NAME: u32 = 0x8007_007B;
/// SHPPFW_DIRCREATE。
const DIR_CREATE: u32 = 0x1;
/// SHPPFW_IGNOREFILENAME。
const IGNORE_FILE_NAME: u32 = 0x4;
/// SHPPFW_NOWRITECHECK。
const NO_WRITE_CHECK: u32 = 0x8;
/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY_ATTRIBUTE: u32 = 0x10;

/// `\`。
const SEPARATOR: u16 = 0x5C;
/// `/`。
const SLASH: u16 = 0x2F;
/// `:`。
const COLON: u16 = 0x3A;

/// 道筋の種類か無いときのエラー (`found`) と、無い道筋の失敗がプロセスで最初か (`first`) からの、答えと最後のエラー。
///
/// # 契約
/// - 拒む: 無い・途中が無い・使えない名前以外のエラーは `None`
/// - 後: 在るフォルダーは S_OK と ERROR_INVALID_PARAMETER、ファイルは 0x8007010B、使えない名前は 0x8007007B、無ければ 0x80070003 と、
///   最初なら 0、後は ERROR_PATH_NOT_FOUND @kani(shell_prepare_answers)
#[must_use]
#[flux_rs::spec(fn(Result<Kind, WinError>, bool) -> Option<(u32, WinError)>)]
const fn answer(found: Result<Kind, WinError>, first: bool) -> Option<(u32, WinError)> {
    match (found, first) {
        (Ok(Kind::Directory), _) => Some((S_OK, WinError::INVALID_PARAMETER)),
        (Ok(Kind::File), _) => Some((NOT_DIRECTORY, WinError::DIRECTORY)),
        (Err(WinError::INVALID_NAME), _) => Some((INVALID_NAME, WinError::INVALID_NAME)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), true) => Some((PATH_NOT_FOUND, WinError::SUCCESS)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), false) => Some((PATH_NOT_FOUND, WinError::PATH_NOT_FOUND)),
        (Err(_), _) => None,
    }
}

/// 名前 `name` の、最後の `\` より前 (ドライブの根の `\` は残す)。`\` が無ければ空 (SHPPFW_IGNOREFILENAME)。
///
/// # 契約
/// - 後: `name` の始まり @test(prop_the_file_name_is_removed)
#[must_use]
pub fn without_file_name(name: &[u16]) -> &[u16] {
    let Some(at) = name.iter().rposition(|&unit| unit == SEPARATOR) else {
        return &[];
    };
    let keep = if at == 2 && name.get(1) == Some(&COLON) { at.saturating_add(1) } else { at };
    name.get(..keep).absent(Absent::PastEnd, name)
}

/// 道筋の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// 空。
    Empty,
    /// ドライブの根から。
    Rooted,
    /// ドライブも区切りも無い相対。
    Relative,
}

/// 名前 `name` の形。根の無いドライブの名前や `\` で始まる名前は測っていないので `None`。
///
/// # 契約
/// - 後: 空、`X:\` から、区切りもドライブも無いか @test(prop_the_file_name_is_removed)
#[must_use]
fn form(name: &[u16]) -> Option<Form> {
    match name {
        [] => Some(Form::Empty),
        [_, COLON, SEPARATOR, ..] => Some(Form::Rooted),
        [SEPARATOR | SLASH, ..] => None,
        _ if name.contains(&COLON) => None,
        _ => Some(Form::Relative),
    }
}

/// 道筋 `name` の種類か、無いときのエラー。
fn find(state: &mut dyn Shell, name: &[u16]) -> Result<Result<Kind, WinError>, Halt> {
    let attributes = spelled::attributes(state.files(), name)?;
    Ok(attributes.map(|bits| if bits & DIRECTORY_ATTRIBUTE != 0 { Kind::Directory } else { Kind::File }))
}

/// `SHPathPrepareForWriteA(持ち主, 見る所, 道筋, 旗)`。
///
/// # 契約
/// - 拒む: 見る所、DIRCREATE・IGNOREFILENAME・NOWRITECHECK 以外の旗、読めない道筋、[`form`] と [`answer`] の拒むもの
/// - 後: [`answer`] の答えと最後のエラー。DIRCREATE は無いフォルダーを作る。無い道筋は [`Shown::Icon`] の組を覚えさせる @test(only_the_first_missing_path_has_no_error) @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests pathwrite::the_default_host_matches_windows) @test(sake::guests shprepare::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、記憶域の失敗。
pub fn sh_path_prepare_for_write_a(state: &mut dyn Shell, (_owner, site, path, flags): (Hwnd, Va, TextIn<Ansi>, Flags)) -> Result<Answer, Halt> {
    let case = Shell32Case::UnmeasuredPrepare;
    if site.get() != 0 || flags.0 & !(DIR_CREATE | IGNORE_FILE_NAME | NO_WRITE_CHECK) != 0 {
        return Err(refused(case));
    }
    let given = refuse_fault(read_text(state.files(), path.va(), Chars::Ansi), case)?;
    let name = if flags.0 & IGNORE_FILE_NAME != 0 { without_file_name(&given) } else { &given[..] };
    let form = form(name).ok_or_else(|| refused(case))?;
    let found = match form {
        Form::Empty => return Ok(Answer::fail(WinError::PATH_NOT_FOUND, S_OK)),
        Form::Relative => Err(WinError::PATH_NOT_FOUND),
        Form::Rooted => find(state, name)?,
    };
    let missing = matches!(found, Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND));
    let found = if missing && form == Form::Rooted && flags.0 & DIR_CREATE != 0 {
        let made = make_all(state.files(), name)?;
        if settled(made) { find(state, name)? } else { Err(made) }
    } else {
        found
    };
    let known = state.known();
    let (value, error) = answer(found, !known.missing_prepared).ok_or_else(|| refused(case))?;
    if value == PATH_NOT_FOUND {
        known.missing_prepared = true;
        known.lookups.shown(Shown::Icon);
    }
    Ok(Answer::fail(error, value))
}
