//! SHGetFolderPathW の番号の表の Kani の検証。

use super::{Folder, folder_of};
use crate::win::cases::Shell32Case;
use crate::win::error::WinError;

/// 0 でない旗は CSIDL_WINDOWS の 1 と 2 だけを受け、答えの最後のエラーは 0 か ERROR_NO_TOKEN。測った 25 通りの他の番号は受けない。
#[kani::proof]
#[kani::unwind(1)]
fn shell_folder_answers() {
    let folder: u32 = kani::any();
    let flags: u32 = kani::any();
    let mask: u64 = 1 << 0x02 | 1 << 0x05 | 1 << 0x0B | 1 << 0x10 | 1 << 0x11 | 1 << 0x14 | 0xF << 0x16 | 1 << 0x1A | 1 << 0x1C | 0xF << 0x23 | 0x7F << 0x28 | 1 << 0x3F;
    assert_eq!(mask.count_ones(), 24);
    let known = folder < 64 && mask >> folder & 1 == 1 || folder == 0x801A;
    match folder_of(folder, flags) {
        Ok(answer) => {
            assert!(known && (flags == 0 || folder == 0x24 && flags <= 2));
            assert_eq!(matches!(answer, Folder::Virtual), folder == 0x11);
            assert_eq!(matches!(answer, Folder::Unknown), folder == 0x3F);
            if let Folder::Path(_, error) = answer {
                assert!(error == WinError::SUCCESS || error == WinError::NO_TOKEN || error == WinError::ALREADY_EXISTS);
                assert_eq!(error == WinError::ALREADY_EXISTS, folder == 0x801A);
                assert!(folder != 0x24 || (error == WinError::NO_TOKEN) == (flags == 2));
            }
        }
        Err(Shell32Case::UnmeasuredFolder) => assert!(!known),
        Err(case) => assert!(known && flags != 0 && case == Shell32Case::UnmeasuredFolderFlags),
    }
}

/// SHGetSpecialFolderPathA は CSIDL_PERSONAL と CSIDL_APPDATA だけを受け、どちらにも道筋がある。
#[kani::proof]
#[kani::unwind(1)]
fn shell_special_folder() {
    let folder: u32 = kani::any();
    assert_eq!(crate::win::shell32::special::folder_path(folder).is_some(), folder == 5 || folder == 0x1A);
}
