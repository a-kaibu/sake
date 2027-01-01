//! フォルダーの問い合わせの旗 (guest/folderflags.golden)。

use super::Asked;

#[cfg(test)]
mod tests;

/// CSIDL_FLAG_CREATE と KF_FLAG_CREATE。
pub(crate) const CREATE: u32 = 0x8000;
/// CSIDL_FLAG_DONT_VERIFY。
const DONT_VERIFY: u32 = 0x4000;
/// CSIDL_FLAG_PER_USER_INIT と KF_FLAG_INIT。
const INIT: u32 = 0x0800;
/// KF_FLAG_NOT_PARENT_RELATIVE。
const NOT_PARENT_RELATIVE: u32 = 0x0200;
/// KF_FLAG_DEFAULT_PATH。
const DEFAULT_PATH: u32 = 0x0400;
/// 道筋を返す CSIDL の関数で、作る指定のほかに答えを変えない旗。
const CSIDL_QUIET: u32 = DONT_VERIFY | 0x2000 | 0x1000 | DEFAULT_PATH | NOT_PARENT_RELATIVE | 0x0100;
/// SHGetKnownFolderPath の、答えを変えない旗。
const KNOWN_QUIET: u32 = 0x0001 | 0x0100 | 0x1000 | 0x2000 | DONT_VERIFY | 0x1_0000 | 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000;

/// CSIDL の旗 `flags` がフォルダーを作る指定か。
///
/// # 契約
/// - 拒む: 測っていない旗と、確かめる (CSIDL_FLAG_DONT_VERIFY の無い) CSIDL_FLAG_PER_USER_INIT は `None`
/// - 後: CSIDL_FLAG_CREATE があり CSIDL_FLAG_DONT_VERIFY が無ければ真 @test(prop_dont_verify_cancels_create)
#[must_use]
pub(crate) const fn path_creates(flags: u32) -> Option<bool> {
    let verifies = flags & DONT_VERIFY == 0;
    let known = if verifies { CREATE | CSIDL_QUIET } else { CREATE | CSIDL_QUIET | INIT };
    if flags & !known != 0 {
        return None;
    }
    Some(verifies && flags & CREATE != 0)
}

/// ITEMIDLIST を返す関数の CSIDL の旗 `flags` がフォルダーを作る指定か。
///
/// # 契約
/// - 拒む: [`path_creates`] の拒むものと、ITEMIDLIST の形を変える CSIDL_FLAG_NO_ALIAS (0x1000) は `None`
/// - 後: [`path_creates`] の答え @test(prop_dont_verify_cancels_create)
#[must_use]
pub(crate) const fn location_creates(flags: u32) -> Option<bool> {
    if flags & 0x1000 != 0 { None } else { path_creates(flags) }
}

/// SHGetKnownFolderPath の旗 `flags` の問い方。
///
/// # 契約
/// - 拒む: 測っていない旗と組、KF_FLAG_INIT、KF_FLAG_DEFAULT_PATH の無い KF_FLAG_NOT_PARENT_RELATIVE は `None`
/// - 後: KF_FLAG_CREATE は作る指定、KF_FLAG_DEFAULT_PATH は既定の道筋、他は今の道筋 @test(prop_a_known_folder_flag_has_one_meaning)
#[must_use]
pub(crate) const fn known_asked(flags: u32) -> Option<Asked> {
    let rest = flags & !KNOWN_QUIET;
    if rest == 0 {
        Some(Asked::Current)
    } else if rest == CREATE {
        Some(Asked::Create)
    } else if rest == DEFAULT_PATH || rest == DEFAULT_PATH | NOT_PARENT_RELATIVE {
        Some(Asked::Default)
    } else {
        None
    }
}
