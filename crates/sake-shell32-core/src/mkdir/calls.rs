//! 途中ごとディレクトリを作る関数 (`SHCreateDirectory`・`SHCreateDirectoryExA`・`SHCreateDirectoryExW`) の処理。作る順は
//! [`super`]、規則は guest/shmkdir.golden。

#[cfg(test)]
mod tests;

use sake_kernel32_core::files::chars::Chars;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};
use sake_winfiles::changing::rules::plain_security;
use sake_winfiles::searching::Searching;
use sake_winfiles::spelled;
use sake_winfiles::volume::read_text;

use super::{relative, steps};
use crate::cases::Shell32Case;
use crate::shell::{Shell, refused};

/// ディレクトリが在る (作れたか、前から在った) 答えか。
pub(crate) const fn settled(error: WinError) -> bool {
    matches!(error, WinError::SUCCESS | WinError::ALREADY_EXISTS)
}

/// 名前 `name` のディレクトリを一つ作った答え。
fn make(files: &mut dyn Searching, name: &[u16]) -> Result<WinError, Halt> {
    Ok(match spelled::create(files, name)? {
        Ok(()) => WinError::SUCCESS,
        Err(error) => error,
    })
}

/// 名前 `name` の全体を作り、作れなければ上から順に作った最後の答え。長すぎる道筋は何も作らない (guest/shmkdir.golden の length)。
///
/// # 契約
/// - 後: 在る以外の失敗があれば、そこで終える @test(every_directory_of_the_path_is_made)
pub(crate) fn make_all(files: &mut dyn Searching, name: &[u16]) -> Result<WinError, Halt> {
    let mut error = make(files, name)?;
    if settled(error) || error == WinError::FILENAME_EXCED_RANGE {
        return Ok(error);
    }
    for step in steps(name) {
        error = make(files, step)?;
        if !settled(error) {
            break;
        }
    }
    Ok(error)
}

/// 道筋を途中ごと作り、Windows のエラー番号を返して最後のエラーにも書く。
///
/// # 契約
/// - 拒む: MAX_PATH を超える名前、記述子のある属性、扱わない形の名前、持ち主のある失敗 (持ち主に知らせる窓が出るかは測っていない)
/// - 後: NULL・空・相対の名前は ERROR_BAD_PATHNAME、他は [`make_all`] の答え @test(sake::guests shmkdir::the_default_host_matches_windows)
fn create(state: &mut dyn Shell, chars: Chars, (owner, path, security): (Hwnd, Va, SecurityIn)) -> Result<Answer, Halt> {
    let files = state.files();
    let name = if path.get() == 0 { Vec::new() } else { read_text(files, path, chars)? };
    let error = if relative(&name) {
        WinError::BAD_PATHNAME
    } else {
        plain_security(files.guest(), security)?;
        make_all(files, &name)?
    };
    if owner.0 != 0 && error != WinError::SUCCESS {
        return Err(refused(Shell32Case::OwnedFailure));
    }
    Ok(Answer::fail(error, error.number()))
}

/// `SHCreateDirectory(持ち主, 道筋)` (UTF-16)。
///
/// # Errors
/// [`create`] の拒むもの。
pub fn sh_create_directory(state: &mut dyn Shell, (owner, path): (Hwnd, Va)) -> Result<Answer, Halt> {
    create(state, Chars::Wide, (owner, path, SecurityIn::narrow(Va::new(0))))
}

/// `SHCreateDirectoryExA(持ち主, 道筋, セキュリティ属性)` (既定の ANSI コードページ)。
///
/// # Errors
/// [`create`] の拒むもの。
pub fn sh_create_directory_ex_a(state: &mut dyn Shell, args: (Hwnd, Va, SecurityIn)) -> Result<Answer, Halt> {
    create(state, Chars::Ansi, args)
}

/// `SHCreateDirectoryExW(持ち主, 道筋, セキュリティ属性)` (UTF-16)。
///
/// # Errors
/// [`create`] の拒むもの。
pub fn sh_create_directory_ex_w(state: &mut dyn Shell, args: (Hwnd, Va, SecurityIn)) -> Result<Answer, Halt> {
    create(state, Chars::Wide, args)
}
