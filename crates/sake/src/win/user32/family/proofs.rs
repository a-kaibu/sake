//! 家族の規則の証明: 兄弟の辿り方と点の動かし方。

use super::super::Hwnd;
use super::{moved_points, sibling};

/// 三つの子のどれからでも、次と前は並びの隣で、端の先は無い。
#[kani::proof]
#[kani::unwind(4)]
fn user_family_sibling_step() {
    let children = [Hwnd(kani::any()), Hwnd(kani::any()), Hwnd(kani::any())];
    kani::assume(children[0] != children[1] && children[1] != children[2] && children[0] != children[2]);
    let at: usize = kani::any();
    kani::assume(at < 3);
    let cmd: u32 = kani::any();
    let got = sibling(&children, children[at], cmd);
    match cmd {
        0 => assert_eq!(got, Ok(Some(children[0]))),
        1 => assert_eq!(got, Ok(Some(children[2]))),
        2 => assert_eq!(got, Ok(if at < 2 { Some(children[at + 1]) } else { None })),
        3 => assert_eq!(got, Ok(if at > 0 { Some(children[at - 1]) } else { None })),
        _ => assert_eq!(got, Err(super::NotSibling)),
    }
}

/// 一つの点の x と y は差だけ (折り返して) 動く。
#[kani::proof]
#[kani::unwind(3)]
fn user_family_points_moved() {
    let x: i32 = kani::any();
    let y: i32 = kani::any();
    let dx: i32 = kani::any();
    let dy: i32 = kani::any();
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&x.to_le_bytes());
    bytes[4..].copy_from_slice(&y.to_le_bytes());
    let moved = moved_points(&bytes, dx, dy);
    assert_eq!(moved.len(), 8);
    let got_x = i32::from_le_bytes([moved[0], moved[1], moved[2], moved[3]]);
    let got_y = i32::from_le_bytes([moved[4], moved[5], moved[6], moved[7]]);
    assert_eq!(got_x, x.wrapping_add(dx));
    assert_eq!(got_y, y.wrapping_add(dy));
}

/// 親と番号の語: 子は親の番号と子の番号、親の無いウィンドウは 0 と 0。持ち主のあるウィンドウは GWL_HWNDPARENT と GW_OWNER が持ち主で、GetParent はポップアップだけが持ち主。列挙に現れるのは親の無いウィンドウだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_long_words() {
    let style: u32 = kani::any();
    let parent = Hwnd(kani::any());
    let id: u32 = kani::any();
    let child = super::super::Family::Child { parent, id };
    assert_eq!(super::parent_word(child), parent.0);
    assert_eq!(super::id_word(child), id);
    assert!(!super::listed(child));
    let top = super::super::Family::Top;
    assert_eq!(super::parent_word(top), 0);
    assert_eq!(super::id_word(top), 0);
    assert!(super::listed(top));
    assert_eq!(super::get_parent_word(child, style), parent.0);
    assert_eq!(super::owner_of(child), None);
    assert_eq!(super::get_parent_word(top, style), 0);
    assert_eq!(super::owner_of(top), None);
    let owned = super::super::Family::Owned { owner: parent };
    assert_eq!(super::parent_word(owned), parent.0);
    assert_eq!(super::get_parent_word(owned, style), if style & 0x8000_0000 == 0 { 0 } else { parent.0 });
    assert_eq!(super::owner_of(owned), Some(parent));
    assert_eq!(super::id_word(owned), 0);
    assert!(super::listed(owned));
}

/// GetParent と GW_OWNER: 子は親だけ、持ち主のあるポップアップは持ち主を両方で、重なるウィンドウは GW_OWNER だけで答える。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_get_parent() {
    use super::super::Family;
    use super::{owner, parent_answer};
    let (other, style) = (Hwnd(kani::any()), kani::any::<u32>());
    let child = Family::Child { parent: other, id: kani::any() };
    assert_eq!(parent_answer(child, style), other.0);
    assert_eq!(owner(child), None);
    assert_eq!(parent_answer(Family::Top, style), 0);
    assert_eq!(owner(Family::Top), None);
    let owned = Family::Owned { owner: other };
    assert_eq!(parent_answer(owned, style), if style & 0x8000_0000 != 0 { other.0 } else { 0 });
    assert_eq!(owner(owned), Some(other));
}

/// WS_DISABLED: 止めると足し、動かすと外し、他のビットは変えない。IsWindowEnabled はその逆。
#[kani::proof]
#[kani::unwind(1)]
fn user_window_disabled_style() {
    let style: u32 = kani::any();
    let disabled: bool = kani::any();
    let got = super::disabled_style(style, disabled);
    assert_eq!(got & !super::WS_DISABLED, style & !super::WS_DISABLED);
    assert_eq!(got & super::WS_DISABLED != 0, disabled);
    assert_eq!(super::enabled_answer(got), u32::from(!disabled));
}

/// GetClassNameA が書くバイト: 名前の先頭の min(長さ, 余地) バイトと NUL。
#[kani::proof]
#[kani::unwind(5)]
fn user_class_name_clipped() {
    let name: [u8; 3] = kani::any();
    let room: usize = kani::any();
    kani::assume(room <= 4);
    let got = super::clipped_name(&name, room);
    let kept = if room < 3 { room } else { 3 };
    assert_eq!(got.len(), kept + 1);
    for at in 0..kept {
        assert_eq!(got[at], name[at]);
    }
    assert_eq!(got[kept], 0);
}

/// IsWindowVisible の一段: 無いか隠れたウィンドウは見えず、見える親の無いウィンドウ (持ち主があってもよい) は見え、見える子は親で決まる。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_shown_step() {
    use super::{Shown, shown_step};
    use super::super::Family;
    let parent = Hwnd(kani::any());
    let family = match kani::any::<u8>() {
        0 => Family::Top,
        1 => Family::Owned { owner: parent },
        _ => Family::Child { parent, id: kani::any() },
    };
    assert_eq!(shown_step(None), Shown::No);
    assert_eq!(shown_step(Some((false, family))), Shown::No);
    assert_eq!(shown_step(Some((true, family))), if super::listed(family) { Shown::Yes } else { Shown::Up(parent) });
}
