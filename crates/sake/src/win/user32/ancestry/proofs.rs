//! 木を一段上がる規則の証明。ウィンドウの表を辿る繰り返しと Windows 実機との照合は guest/wintree.c の縦断試験。

use super::{Ancestor, above, ancestor};
use crate::win::user32::{Family, Hwnd};

/// GetAncestor の番号と一段の上がり方: 子はどの番号でも親へ上がり、親の無いウィンドウは GA_ROOTOWNER で WS_POPUP の持ち主へだけ上がる。
/// 任意の番号・様式・子の番号・0 でない親と持ち主。
#[kani::proof]
#[kani::unwind(1)]
fn user_ancestor_step() {
    let (flags, style, id, up): (u32, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(up != 0);
    let Some(wanted) = ancestor(flags) else {
        assert!(flags == 0 || flags > 3);
        return;
    };
    assert!((1..=3).contains(&flags));
    assert_eq!(wanted == Ancestor::Parent, flags == 1);
    assert_eq!(wanted == Ancestor::RootOwner, flags == 3);
    assert_eq!(above(wanted, Family::Child { parent: Hwnd(up), id }, style), Some(Hwnd(up)));
    assert_eq!(above(wanted, Family::Top, style), None);
    let owner = above(wanted, Family::Owned { owner: Hwnd(up) }, style);
    assert_eq!(owner, if flags == 3 && style >= 0x8000_0000 { Some(Hwnd(up)) } else { None });
}
