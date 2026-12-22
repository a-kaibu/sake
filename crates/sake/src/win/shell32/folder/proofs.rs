//! 特別なフォルダーの番号と、尋ねた後の最後のエラーの性質。Windows 実機との照合は guest/folderw.c・guest/oncefolder*.c の縦断試験。

use super::{Asked, Folder, Lookups};
use crate::win::error::WinError;

/// 八つのフォルダーのどれか。
fn any_folder() -> Folder {
    match kani::any::<u8>() {
        0 => Folder::Documents,
        1 => Folder::Roaming,
        2 => Folder::Local,
        3 => Folder::LocalLow,
        4 => Folder::Profile,
        5 => Folder::ProgramData,
        6 => Folder::Windows,
        _ => Folder::System,
    }
}

/// 全ての番号で: フォルダーになるのは測った七つだけで、番号が違えばフォルダーも違う。
#[kani::proof]
#[kani::unwind(1)]
fn shell32_folder_numbers() {
    let (one, two): (u32, u32) = (kani::any(), kani::any());
    let found = Folder::of_csidl(one);
    if found.is_some() {
        assert!(one <= 0x28);
        assert!(one == two || found != Folder::of_csidl(two));
    }
    kani::cover!(found == Some(Folder::Documents), "文書");
}

/// 全ての覚えと尋ね方とフォルダーの組で: 今の道筋を二度尋ねれば二度目は必ず ERROR_NO_TOKEN、作る指定だけが必ず
/// ERROR_ALREADY_EXISTS、覚えは減らず、文書を尋ねても LocalLow と全員のデータの初めの問い合わせは残る。
#[kani::proof]
#[kani::unwind(5)]
fn shell32_folder_errors() {
    let mut lookups = Lookups(kani::any());
    let before = lookups;
    let folder = any_folder();
    let asked = match kani::any::<u8>() {
        0 => Asked::Current,
        1 => Asked::Create,
        _ => Asked::Default,
    };
    let error = lookups.after(folder, asked);
    assert!((asked == Asked::Create) == (error == WinError::ALREADY_EXISTS));
    assert!(lookups.0 & before.0 == before.0);
    let mut again = lookups;
    assert!(again.after(folder, Asked::Current) == WinError::NO_TOKEN && again == lookups);
    if folder == Folder::Documents && before == Lookups::default() {
        for fresh in [Folder::LocalLow, Folder::ProgramData, Folder::Windows, Folder::System] {
            let mut other = lookups;
            assert!(other.after(fresh, Asked::Current) == WinError::SUCCESS);
        }
    }
}
