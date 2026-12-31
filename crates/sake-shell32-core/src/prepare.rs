//! 書く前の道筋の用意 (`SHPathPrepareForWriteA`)。
//!
//! 日本語版 Windows 実機 (808、guest/pathwrite.golden、固定のドライブの道筋) で測った規則:
//! - 在るフォルダー (根も、終わりの `\\` のあるものも) は、最初の呼び出しでも (guest/wizlist.ja-golden) S_OK で、最後のエラーは ERROR_INVALID_PARAMETER。
//! - 無い道筋は、最後の一つだけが無くても HRESULT_FROM_WIN32 (ERROR_PATH_NOT_FOUND) で、何も作らない。最後のエラーは
//!   ERROR_PATH_NOT_FOUND だが、プロセスで最初の呼び出しだけは 0。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_kernel32_core::files::chars::Chars;
use sake_winapi::args::{Ansi, Flags, Hwnd, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winfiles::looking::look;
use sake_winfiles::volume::Kind;

use crate::cases::Shell32Case;
use crate::folders::Shown;
use crate::shell::{Shell, refused};

/// S_OK。
const S_OK: u32 = 0;
/// HRESULT_FROM_WIN32 (ERROR_PATH_NOT_FOUND)。
const PATH_NOT_FOUND: u32 = 0x8007_0003;

/// 道筋の種類か無いときのエラー (`found`) と、プロセスで最初の呼び出しか (`first`) からの、答えと最後のエラー。
///
/// # 契約
/// - 拒む: ファイルと、無い・途中が無い以外のエラーは `None`
/// - 後: 在るフォルダーは S_OK と ERROR_INVALID_PARAMETER、無ければ 0x80070003 と、最初なら 0、後は ERROR_PATH_NOT_FOUND @kani(shell_prepare_answers)
#[must_use]
#[flux_rs::spec(fn(Result<Kind, WinError>, bool) -> Option<(u32, WinError)>)]
const fn answer(found: Result<Kind, WinError>, first: bool) -> Option<(u32, WinError)> {
    match (found, first) {
        (Ok(Kind::Directory), _) => Some((S_OK, WinError::INVALID_PARAMETER)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), true) => Some((PATH_NOT_FOUND, WinError::SUCCESS)),
        (Err(WinError::FILE_NOT_FOUND | WinError::PATH_NOT_FOUND), false) => Some((PATH_NOT_FOUND, WinError::PATH_NOT_FOUND)),
        (Ok(Kind::File) | Err(_), _) => None,
    }
}

/// `SHPathPrepareForWriteA(持ち主, 見る所, 道筋, 旗)`。
///
/// # 契約
/// - 拒む: 0 でない持ち主・見る所・旗、読めない道筋、[`answer`] の拒むもの
/// - 後: [`answer`] の答えと最後のエラー。何も作らないが、無い道筋は [`Shown::Icon`] の組を覚えさせる @test(only_the_first_missing_path_has_no_error) @test(sake::guests oncemarks::the_default_host_matches_windows) @test(sake::guests pathwrite::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと、記憶域の失敗。
pub fn sh_path_prepare_for_write_a(state: &mut dyn Shell, (owner, site, path, flags): (Hwnd, Va, TextIn<Ansi>, Flags)) -> Result<Answer, Halt> {
    let case = Shell32Case::UnmeasuredPrepare;
    if owner.0 != 0 || site.get() != 0 || flags.0 != 0 {
        return Err(refused(case));
    }
    let found = refuse_fault(look(state.files(), path.va(), Chars::Ansi), case)?.map(|seen| seen.kind);
    let known = state.known();
    let (value, error) = answer(found, !known.path_prepared).ok_or_else(|| refused(case))?;
    known.path_prepared = true;
    if found.is_err() {
        known.lookups.shown(Shown::Icon);
    }
    Ok(Answer::fail(error, value))
}
