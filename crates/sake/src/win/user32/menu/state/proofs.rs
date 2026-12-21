//! GetMenuState の答え (`item_state`) の全ての印・種類・項目の数についての性質。Windows 実機との照合は guest/menusep.c の
//! 縦断試験。

use super::item_state;
use crate::win::user32::menu::{Item, Target};

/// 印は MF_GRAYED (1)・MF_DISABLED (2)・MF_CHECKED (8)・システムメニューの絵 (0x20000000) の和、区切りは MF_SEPARATOR (0x800) を足し、サブメニューは
/// 255 までの項目の数を 8 ビット左へずらして MF_POPUP (0x10) を足す。256 以上の項目は答えない。
#[kani::proof]
#[kani::unwind(4)]
fn menu_item_state_bits() {
    let (grayed, disabled, checked, picture): (bool, bool, bool, bool) = (kani::any(), kani::any(), kani::any(), kani::any());
    let kind: u8 = kani::any();
    let id: u16 = kani::any();
    let target = match kind % 3 {
        0 => Target::Command(id),
        1 => Target::Separator(id),
        _ => Target::Popup(u32::from(id)),
    };
    let count: usize = kani::any();
    kani::assume(count <= 0x1FF);
    let entry = Item { checked, grayed, disabled, target, text: Vec::new(), picture, data: 0, measured: false };
    let marks = u32::from(grayed) | u32::from(disabled) << 1 | u32::from(checked) << 3 | u32::from(picture) << 29;
    let got = item_state(&entry, matches!(target, Target::Popup(_)).then_some(count));
    match target {
        Target::Command(_) => assert_eq!(got, Some(marks)),
        Target::Separator(_) => assert_eq!(got, Some(marks | 0x800)),
        Target::Popup(_) if count <= 0xFF => assert_eq!(got, u32::try_from(count).ok().map(|count| marks | count << 8 | 0x10)),
        Target::Popup(_) => assert_eq!(got, None),
    }
}
