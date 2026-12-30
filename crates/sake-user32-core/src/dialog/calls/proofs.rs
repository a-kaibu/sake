//! ダイアログの項目の子を探す規則の証明。

use sake_winapi::args::Hwnd;

use super::first_item;
use crate::window::Family;

/// GetDlgItem の子: 並びの順で最初の、親と番号の当たる子。他の親の子と親の無いウィンドウは当たらない。
#[kani::proof]
#[kani::unwind(4)]
fn user_dialog_item_lookup() {
    let parent = Hwnd(kani::any());
    let id: u32 = kani::any();
    let families = [
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
        if kani::any() { Family::Top } else { Family::Child { parent: Hwnd(kani::any()), id: kani::any() } },
    ];
    let children = [(Hwnd(1), families[0]), (Hwnd(2), families[1]), (Hwnd(3), families[2])];
    let wanted = Family::Child { parent, id };
    let expected = if families[0] == wanted { Some(Hwnd(1)) } else if families[1] == wanted { Some(Hwnd(2)) } else if families[2] == wanted { Some(Hwnd(3)) } else { None };
    assert_eq!(first_item(&children, parent, id), expected);
}
