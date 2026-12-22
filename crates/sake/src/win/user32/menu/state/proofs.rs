//! GetMenuState の答え (`item_state`) の全ての印・種類・項目の数についての性質。Windows 実機との照合は guest/menusep.c の
//! 縦断試験。

use super::{Change, change_of, item_state, marked, marks_of, named};
use crate::win::cases::User32Case;
use crate::win::user32::menu::{Item, Target};

/// 印は MF_GRAYED (1)・MF_DISABLED (2)・MF_CHECKED (8)・システムメニューの絵 (0x20000000) の和、区切りは MF_SEPARATOR (0x800) を足し、サブメニューは
/// 255 までの項目の数を 8 ビット左へずらして MF_POPUP (0x10) を足す。256 以上の項目は答えない。
#[kani::proof]
#[kani::unwind(4)]
fn menu_item_state_bits() {
    let (grayed, disabled, checked, picture, radio): (bool, bool, bool, bool, bool) = (kani::any(), kani::any(), kani::any(), kani::any(), kani::any());
    let kind: u8 = kani::any();
    let id: u16 = kani::any();
    let target = match kind % 4 {
        0 => Target::Command(id),
        1 => Target::Separator(id),
        2 => Target::Linked { id, sub: kani::any(), separator: kani::any() },
        _ => Target::Popup(u32::from(id)),
    };
    let count: usize = kani::any();
    kani::assume(count <= 0x1FF);
    let entry = Item { checked, grayed, disabled, target, text: Vec::new(), picture, data: 0, radio, measured: false };
    let marks = u32::from(grayed) | u32::from(disabled) << 1 | u32::from(checked) << 3 | u32::from(picture) << 29;
    let got = item_state(&entry, target.submenu().map(|_| count));
    match target {
        Target::Command(_) => assert_eq!(got, Some(marks | u32::from(radio) << 9)),
        Target::Separator(_) => assert_eq!(got, Some(marks | 0x800)),
        Target::Popup(_) | Target::Linked { .. } if count <= 0xFF => assert_eq!(got, u32::try_from(count).ok().map(|count| marks | count << 8 | 0x10)),
        Target::Popup(_) | Target::Linked { .. } => assert_eq!(got, None),
    }
}

/// SetMenuItemInfoA は、印の三つのビットの他の状態と、四つの欄の組の他を拒む。印は三つのビットと一対一。
#[kani::proof]
#[kani::unwind(1)]
fn menu_info_changes() {
    let (mask, kind, state): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    let marks = marks_of(state);
    assert_eq!(marks.is_some(), state & !0xB == 0);
    if let Some(marks) = marks {
        assert_eq!(u32::from(marks.grayed) | u32::from(marks.disabled) << 1 | u32::from(marks.checked) << 3, state);
    }
    let want = match mask {
        0x4 => Ok(Change::Submenu),
        0x1 => marks.map(Change::Marks).ok_or(User32Case::OtherMenuState),
        0x10 | 0x11 if kind != 0 => Err(User32Case::OtherMenuType),
        0x10 => Ok(Change::Name(None)),
        0x11 => marks.map(|marks| Change::Name(Some(marks))).ok_or(User32Case::OtherMenuState),
        _ => Err(User32Case::OtherMenuStateMask),
    };
    assert_eq!(change_of(mask, kind, state), want);
}

/// 名前を付けた区切りは同じ番号の普通の項目になり、区切りの印はいつも灰色で選べない。
#[kani::proof]
#[kani::unwind(1)]
fn menu_info_items() {
    let id: u16 = kani::any();
    let target = match kani::any::<u8>() % 4 {
        0 => Target::Command(id),
        1 => Target::Separator(id),
        2 => Target::Linked { id, sub: kani::any(), separator: kani::any() },
        _ => Target::Popup(kani::any()),
    };
    assert_eq!(named(target), if target == Target::Separator(id) { Target::Command(id) } else { target });
    let state: u32 = kani::any();
    if let Some(marks) = marks_of(state) {
        let bar = target == Target::Separator(id);
        assert_eq!(marked(target, marks), (bar || state & 1 != 0, bar || state & 2 != 0, state & 8 != 0));
        assert_eq!(marked(named(target), marks), (state & 1 != 0, state & 2 != 0, state & 8 != 0));
    }
}
