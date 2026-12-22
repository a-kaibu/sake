//! 木を一段上がる規則の証明。ウィンドウの表を辿る繰り返しと Windows 実機との照合は guest/wintree.c の縦断試験。

use super::{Ancestor, Climb, Reach, above, ancestor, climb, top_child, top_reach};
use crate::win::user32::desktop::DESKTOP;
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

/// IsChild の一段: 子は親と比べ、違えばその親へ上がる。親の無いウィンドウは持ち主が探す親でも上がらない。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_climb() {
    let (id, up, parent): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
    match climb(Family::Child { parent: Hwnd(up), id }, parent) {
        Climb::Arrived => assert_eq!(up, parent),
        Climb::Up(next) => assert!(next == Hwnd(up) && up != parent),
        Climb::Ended => panic!("子は必ず上がる"),
    }
    assert_eq!(climb(Family::Top, parent), Climb::Ended);
    assert_eq!(climb(Family::Owned { owner: Hwnd(up) }, parent), Climb::Ended);
}

/// GetTopWindow の答え: 二つまでの任意の子の並びの先頭、空なら 0。
#[kani::proof]
#[kani::unwind(1)]
fn user_top_child() {
    let children = [Hwnd(kani::any()), Hwnd(kani::any())];
    assert_eq!(top_child(&[]), 0);
    assert_eq!(top_child(&children[..1]), children[0].0);
    assert_eq!(top_child(&children), children[0].0);
}

/// EnumChildWindows の範囲: NULL は最上位だけ、デスクトップは子孫も、他の番号はそのウィンドウの子孫。任意の番号。
#[kani::proof]
#[kani::unwind(1)]
fn user_child_enum_reach() {
    let parent: u32 = kani::any();
    let reach = top_reach(parent);
    assert_eq!(reach == Some(Reach::Tops), parent == 0);
    assert_eq!(reach == Some(Reach::Descendants), parent == DESKTOP);
    assert_eq!(reach.is_none(), parent != 0 && parent != DESKTOP);
}
