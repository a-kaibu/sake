//! AppendMenuA の旗の扱い (`appended`) の全ての旗についての性質。Windows 実機との照合は guest/menusep.c の縦断試験。

use super::{Appended, appended, named};

/// MF_SEPARATOR だけは区切り、MF_POPUP だけはサブメニュー、MF_GRAYED と MF_CHECKED だけは名前の項目 (印は旗のとおり)、
/// 他の全ての旗は測っていない。
#[kani::proof]
#[kani::unwind(4)]
fn append_menu_kinds() {
    let flags: u32 = kani::any();
    let expected = match flags {
        0x0800 => Appended::Separator,
        0x0010 => Appended::Popup,
        0 | 1 | 8 | 9 => Appended::Text { grayed: flags & 1 != 0, checked: flags & 8 != 0 },
        _ => Appended::Unmeasured,
    };
    assert_eq!(appended(flags), expected);
}

/// NULL の名前は印の無い名前の項目だけを区切りにし、他の種類は変えない。
#[kani::proof]
#[kani::unwind(1)]
fn null_names_become_separators() {
    let (flags, name): (u32, u32) = (kani::any(), kani::any());
    let kind = appended(flags);
    let given = named(kind, name);
    if flags == 0 && name == 0 {
        assert_eq!(given, Appended::Separator);
    } else {
        assert_eq!(given, kind);
    }
}
