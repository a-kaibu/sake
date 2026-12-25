//! 特別なフォルダーの番号と、尋ねた後の最後のエラーの性質。Windows 実機との照合は guest/folderw.c・guest/oncefolder*.c・guest/oncepairs.c・
//! guest/oncemarks.c の縦断試験。

use super::{Asked, EVERY, Folder, Lookups, PERSONAL, PROFILE, Shown};
use crate::win::error::WinError;

/// フォルダーのどれか: LocalLow か、番号のあるもの。
fn any_folder() -> Folder {
    Folder::of_csidl(kani::any()).unwrap_or(Folder::LocalLow)
}

/// 全ての番号で: フォルダーになるのは測った 22 個だけで、番号が違えばフォルダーも違う。
#[kani::proof]
#[kani::unwind(1)]
fn shell32_folder_numbers() {
    let (one, two): (u32, u32) = (kani::any(), kani::any());
    let found = Folder::of_csidl(one);
    let mask: u64 = 1 << 0x02 | 1 << 0x05 | 1 << 0x0B | 1 << 0x10 | 1 << 0x14 | 0xF << 0x16 | 1 << 0x1A | 1 << 0x1C | 0xF << 0x23 | 0x7F << 0x28;
    assert_eq!(mask.count_ones(), 22);
    assert_eq!(found.is_some(), one < 64 && mask >> one & 1 == 1);
    if found.is_some() {
        assert!(one == two || found != Folder::of_csidl(two));
    }
    kani::cover!(found == Some(Folder::Documents), "文書");
}

/// 全ての覚えと尋ね方とフォルダーの組で: 今の道筋を二度尋ねれば二度目は必ず ERROR_NO_TOKEN、作る指定だけが必ず
/// ERROR_ALREADY_EXISTS、覚えは減らず全ての組の内に留まり、既定の道筋は文書の組だけを覚えさせる。道筋を尋ねない動作はどれも文書の組を
/// 覚えさせる。初めに文書を尋ねても、他の組の初めの問い合わせは残る。
#[kani::proof]
#[kani::unwind(1)]
fn shell32_folder_errors() {
    let mut lookups = Lookups(kani::any());
    kani::assume(lookups.0 & !EVERY == 0);
    let before = lookups;
    let folder = any_folder();
    let own = folder.group();
    assert!(own.is_power_of_two() && own & EVERY == own && folder.base() & own == 0);
    let asked = match kani::any::<u8>() {
        0 => Asked::Current,
        1 => Asked::Create,
        _ => Asked::Default,
    };
    let error = lookups.after(folder, asked);
    assert!((asked == Asked::Create) == (error == WinError::ALREADY_EXISTS));
    assert!(lookups.0 & before.0 == before.0 && lookups.0 & !EVERY == 0);
    let learned = lookups.0 & !before.0;
    assert!(asked != Asked::Default || learned & !PERSONAL == 0);
    assert!(asked != Asked::Current || learned & !(own | PERSONAL) == 0);
    let mut again = lookups;
    assert!(again.after(folder, Asked::Current) == if asked == Asked::Default && lookups.0 & own == 0 { WinError::SUCCESS } else { WinError::NO_TOKEN });
    assert!(again.after(folder, Asked::Current) == WinError::NO_TOKEN);
    let shown = match kani::any::<u8>() {
        0 => Shown::Icon,
        1 => Shown::EmptyName,
        _ => Shown::Localized,
    };
    let mut after = before;
    after.shown(shown);
    assert!(after.0 & before.0 == before.0 && after.0 & PERSONAL != 0);
    assert!((shown == Shown::Icon) == (after.0 & !before.0 & !PERSONAL == 0 && before.0 & PROFILE == 0) || before.0 & PROFILE != 0);
    if folder == Folder::Documents && before == Lookups::default() && asked == Asked::Current {
        let other = any_folder();
        let mut fresh = lookups;
        let expected = if other.group() == PERSONAL { WinError::NO_TOKEN } else { WinError::SUCCESS };
        assert!(fresh.after(other, Asked::Current) == expected);
    }
}
