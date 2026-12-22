//! システムのクラスの登録の中身の表の性質。

use super::system_info;

/// 測ったクラスは全て引け、アトムは 0 でなくゲストのクラスの番号 (0xC000 から) と重ならず、互いに違う。長さ 4 までのどの名前もそれらに当たるのは EDIT だけ。
#[kani::proof]
#[kani::unwind(20)]
fn user_system_class_info() {
    const NAMES: [&[u8]; 9] = [b"BUTTON", b"COMBOBOX", b"EDIT", b"LISTBOX", b"SCROLLBAR", b"STATIC", b"SYSTABCONTROL32", b"MSCTLS_TRACKBAR32", b"MSCTLS_UPDOWN32"];
    let (one, other): (usize, usize) = (kani::any(), kani::any());
    kani::assume(one < NAMES.len() && other < NAMES.len());
    let (Some(a), Some(b)) = (system_info(NAMES[one]), system_info(NAMES[other])) else { panic!() };
    assert!(a.atom != 0 && a.atom < 0xC000);
    assert!((a.atom == b.atom) == (one == other));
    let name: [u8; 4] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= name.len());
    assert!(system_info(&name[..len]).is_none() || &name[..len] == b"EDIT");
}
