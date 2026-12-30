//! 兄弟の辿り方とクラスの名前の切り詰めの証明。

use sake_winapi::args::Hwnd;

use super::sibling;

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
