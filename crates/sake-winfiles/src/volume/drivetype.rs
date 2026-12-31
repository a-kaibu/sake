//! ドライブの種類 (kernel32 の `GetDriveTypeA`・`GetDriveTypeW`)。sake の機械のドライブは C: だけで、固定のドライブ
//! ([`super`])。

use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::place::{Place, Target, look};
use super::{Encoding, Volumes};

/// DRIVE_NO_ROOT_DIR (根でない、または無いドライブ)。
const DRIVE_NO_ROOT_DIR: u32 = 1;
/// DRIVE_FIXED (sake の C: は固定のドライブ)。
const DRIVE_FIXED: u32 = 3;

/// 名前の指すもの `place` の種類と、書く最後のエラー (無ければ変えない)。
///
/// # 契約
/// - 後: 根の形か区切りで終わる名前で、根・在るディレクトリ・在るファイルを指せば DRIVE_FIXED、他は DRIVE_NO_ROOT_DIR。根でないディレクトリだけは ERROR_NOT_A_REPARSE_POINT を書く @kani(drive_root_forms) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(Place) -> (u32{v: v == 1 || v == 3}, Option<WinError>))]
pub(super) const fn drive_type(place: Place) -> (u32, Option<WinError>) {
    match (place.closed, place.target) {
        (true, Target::Root | Target::File) => (DRIVE_FIXED, None),
        (true, Target::Directory) => (DRIVE_FIXED, Some(WinError::NOT_A_REPARSE_POINT)),
        (false, _) | (true, Target::Empty | Target::OtherDrive | Target::Device | Target::Invalid | Target::NoFile | Target::NoPath) => (DRIVE_NO_ROOT_DIR, None),
    }
}

/// A 版か W 版の GetDriveType。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`drive_type`] の種類と最後のエラー (NULL の名前は現在のドライブ) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
fn get_drive_type(state: &mut dyn Volumes, chars: Encoding, root: Va) -> Result<Answer, Halt> {
    match drive_type(look(state, root, chars)?) {
        (kind, Some(error)) => Ok(Answer::fail(error, kind)),
        (kind, None) => Ok(Answer::new(kind)),
    }
}

/// `GetDriveTypeA` (名前は既定の ANSI コードページ)。
///
/// # Errors
/// [`look`] の拒むもの。
pub fn get_drive_type_a(state: &mut dyn Volumes, (root,): (Va,)) -> Result<Answer, Halt> {
    get_drive_type(state, Encoding::Ansi, root)
}

/// [`get_drive_type_a`] の UTF-16 版。
///
/// # Errors
/// [`look`] の拒むもの。
pub fn get_drive_type_w(state: &mut dyn Volumes, (root,): (Va,)) -> Result<Answer, Halt> {
    get_drive_type(state, Encoding::Wide, root)
}
