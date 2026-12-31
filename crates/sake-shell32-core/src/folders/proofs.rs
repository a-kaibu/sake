//! 特別なフォルダーの番号と、尋ねた後の最後のエラーの性質。Windows 実機との照合は guest/folderw.c・guest/oncefolder*.c・guest/oncepairs.c・
//! guest/oncemarks.c・guest/knownfolders.c の縦断試験。

use super::{Asked, EVERY, Folder, Lookups, PERSONAL, PROFILE, Shown, Told};

/// フォルダーのどれか: 番号の無い LocalLow と保存したゲームとダウンロードか、番号のあるもの。
fn any_folder() -> Folder {
    match kani::any::<u8>() {
        0 => Folder::LocalLow,
        1 => Folder::SavedGames,
        2 => Folder::Downloads,
        _ => Folder::of_csidl(kani::any()).unwrap_or(Folder::LocalLow),
    }
}

/// 全ての番号で: フォルダーになる番号は測った 46 個だけで、番号が違えばフォルダーも違う。同じフォルダーの番号は、デスクトップ、
/// お気に入り、スタートアップ、全員のスタートアップの二つずつだけ。
#[kani::proof]
#[kani::unwind(1)]
fn shell32_folder_numbers() {
    let (one, two): (u32, u32) = (kani::any(), kani::any());
    let found = Folder::of_csidl(one);
    let old: u64 = 1 << 0x02 | 1 << 0x05 | 1 << 0x0B | 1 << 0x10 | 1 << 0x14 | 0xF << 0x16 | 1 << 0x1A | 1 << 0x1C | 0xF << 0x23 | 0x7F << 0x28;
    let added: u64 = 1 | 0xF << 0x06 | 0x3 << 0x0D | 1 << 0x13 | 1 << 0x15 | 1 << 0x1B | 0x7 << 0x1D | 0x7 << 0x20 | 1 << 0x27 | 0x3 << 0x2F | 0xF << 0x35 | 1 << 0x3B;
    let mask = old | added;
    assert_eq!(mask.count_ones(), 46);
    assert_eq!(found.is_some(), one < 64 && mask >> one & 1 == 1);
    if found.is_some() && one != two && found == Folder::of_csidl(two) {
        let pair = (one.min(two), one.max(two));
        assert!(matches!(pair, (0x00, 0x10) | (0x06, 0x1F) | (0x07, 0x1D) | (0x18, 0x1E)));
    }
    kani::cover!(found == Some(Folder::Documents), "文書");
}

/// 全ての覚えと尋ね方とフォルダーの組で: 今の道筋を二度尋ねれば二度目は必ず ERROR_NO_TOKEN、作る指定だけが必ず
/// ERROR_ALREADY_EXISTS、覚えは減らず全ての組の内に留まり、既定の道筋は文書の組だけを覚えさせる。[`Folder::nested`] の
/// フォルダーの今の道筋は、初めでも ERROR_NO_TOKEN。道筋を尋ねない動作はどれも文書の組を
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
    assert!((asked == Asked::Create) == (error == Told::AlreadyExists));
    assert!(lookups.0 & before.0 == before.0 && lookups.0 & !EVERY == 0);
    let learned = lookups.0 & !before.0;
    assert!(asked != Asked::Default || learned & !PERSONAL == 0);
    assert!(asked != Asked::Current || learned & !(own | PERSONAL) == 0);
    assert!(!(folder.nested() && asked == Asked::Current) || error == Told::NoToken);
    let mut again = lookups;
    assert!(again.after(folder, Asked::Current) == if asked == Asked::Default && lookups.0 & own == 0 && !folder.nested() { Told::Success } else { Told::NoToken });
    assert!(again.after(folder, Asked::Current) == Told::NoToken);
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
        let expected = if other.group() == PERSONAL || other.nested() { Told::NoToken } else { Told::Success };
        assert!(fresh.after(other, Asked::Current) == expected);
    }
}
