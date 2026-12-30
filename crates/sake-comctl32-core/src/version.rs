//! comctl32 の版を答える `DllGetVersion`。

use sake_winapi::dllversion::{self, DllVersion};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

/// comctl32.dll の版 (808 の Windows 11 の、5.82 の方)。
const VERSION: DllVersion = DllVersion { file: [5, 82, 0x295A, 0x2149], platform: 2 };

/// `DllGetVersion(構造体)`。
///
/// # 契約
/// - 拒む: [`dllversion::dll_get_version`] の拒むもの
/// - 後: 版 [`VERSION`] の [`dllversion::dll_get_version`] @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn dll_get_version(mut guest: Guest<'_>, (info,): (Va,)) -> Result<Answer, Halt> {
    dllversion::dll_get_version(&mut guest, info, VERSION)
}
