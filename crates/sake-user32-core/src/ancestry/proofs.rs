//! 木を一段上がる規則の証明。ウィンドウの表を辿る繰り返しは性質の試験、Windows 実機との照合は guest/wintree.c の縦断試験。

use sake_winapi::args::Hwnd;

use super::{Ancestor, Climb, above, ancestor, climb, id_word, listed, parent_answer, parent_word, top_child};
use crate::window::{DESKTOP, Family};

/// GetAncestor の番号と一段の上がり方: 子はどの番号でも親へ上がり、持ち主のあるウィンドウは GA_ROOTOWNER で WS_POPUP の持ち主へ、
/// SetWindowLong で WS_CHILD にしたものはデスクトップへだけ上がる (guest/restylechild.golden の restyled)。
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
    let expected = if flags != 3 {
        None
    } else if style & 0x4000_0000 != 0 {
        Some(Hwnd(DESKTOP))
    } else if style >= 0x8000_0000 {
        Some(Hwnd(up))
    } else {
        None
    };
    assert_eq!(owner, expected);
    // GA_ROOTOWNER の一段は GetParent の答え。名前を書いて、parent_answer を変える PR の CI がこの証明を解くようにする。
    let parent = parent_answer(Family::Owned { owner: Hwnd(up) }, style);
    assert_eq!(owner, if flags == 3 && parent != 0 { Some(Hwnd(parent)) } else { None });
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

/// 親と番号の語: 子は親の番号と子の番号、親の無いウィンドウは 0 と 0。持ち主のあるウィンドウは GWL_HWNDPARENT が持ち主。列挙に現れるのは親の無いウィンドウだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_long_words() {
    let parent = Hwnd(kani::any());
    let id: u32 = kani::any();
    let child = Family::Child { parent, id };
    assert_eq!(parent_word(child), parent.0);
    assert_eq!(id_word(child), id);
    assert!(!listed(child));
    let top = Family::Top;
    assert_eq!(parent_word(top), 0);
    assert_eq!(id_word(top), 0);
    assert!(listed(top));
    let owned = Family::Owned { owner: parent };
    assert_eq!(parent_word(owned), parent.0);
    assert_eq!(id_word(owned), 0);
    assert!(listed(owned));
}
